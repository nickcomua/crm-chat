//! A local copy of what others edit or delete (KAM-50).
//!
//! When someone edits or deletes a message in a cloud chat, TDLib replaces
//! or drops its own copy, and deletes the message's downloaded files. This
//! client remembers the incoming messages it has shown (`Seen`, the newest
//! 5,000 per account) and keeps that buffer under the account's
//! `history/seen/` directory, so it outlasts a restart. When one is edited
//! or deleted it saves what it had in the chat's record under `history/`.
//! Everything stays on the device: on disk for the native shells, in the
//! Origin Private File System for the browser.
//!
//! Files: once a remembered message's file is on the device (downloaded
//! now, or before), the client links it under `history/files/` (a hard link
//! where the file system has them, which costs no space; a copy of a small
//! file where not). TDLib unlinks its own copy when Telegram deletes the
//! message; the link keeps the bytes, and moves into the account's `kept/`
//! directory under a negative file id, as kept secret media does
//! (`kept.rs`). Nothing is downloaded for this. A message forgotten from
//! the buffer loses its link.
//!
//! History pages then show earlier texts on an edited message, and a
//! deleted message as a kept copy marked `deleted`. A chat's deleted
//! messages are listed newest first (`deleted_messages`) and can be cleared
//! with their files (`clear_deleted`).
//!
//! Only messages from others: what this account edits or deletes itself it
//! already knows. Self-destructing media has its own copy (`kept.rs`).
//!
//! Auto-delete timers: a message whose timer ran out is kept the same way,
//! and marked `expired` too, as nobody took it back. For these the account's
//! own messages are remembered as well, and their files are downloaded
//! without waiting for a tap (up to `FETCH_LIMIT`): Telegram drops the file
//! with the message.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tdlib_rs::{enums, functions, types};

use super::{chat_tdlib_id, enrich, valid_account_id, Client, Message, Reply, DELETED_REPLY};
use crate::kept::{kept_file_id, kept_path};
use crate::media::MediaKind;
use crate::places::now;
use crate::rt::blocking;
use crm_chat_network::whole::make_inside;

/// Messages remembered per account; the oldest are forgotten.
const SEEN_LIMIT: usize = 5_000;

/// The buffer is written at most this often (a chat's file at a time).
const SAVE_EVERY: Duration = Duration::from_secs(10);

/// Where hard links are refused (the browser's file system), files up to
/// this size are copied instead; larger ones are not kept.
const COPY_LIMIT: u64 = 20 * 1024 * 1024;

/// Larger files of messages with an auto-delete timer wait for a tap.
const FETCH_LIMIT: i64 = 100_000_000;

/// How far this device's clock may be behind Telegram's when a message whose
/// timer ran out is told from one deleted by hand.
const CLOCK_SLACK: i32 = 60;

/// A remembered message, by chat and message id.
type At = (i64, i64);

/// A message's full file, or its preview image.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Part {
    File,
    Thumb,
}

/// A remembered message's file to link once it is on the device.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Wanted {
    at: At,
    part: Part,
    file_id: i32,
    /// Where TDLib has it, when it said so (`updateFile`); else asked.
    path: Option<String>,
    /// The message has an auto-delete timer: downloaded when not here yet.
    fetch: bool,
}

/// One TDLib client's remembered messages.
#[derive(Default)]
struct Buffer {
    messages: HashMap<At, Message>,
    /// Oldest first.
    order: VecDeque<At>,
    /// TDLib's file ids of this session's remembered messages (a sticker's
    /// file may be several messages'). Ids from a saved buffer belong to an
    /// earlier session and are not here.
    files: HashMap<i32, Vec<(At, Part)>>,
    /// Files to link.
    wanted: Vec<Wanted>,
    /// Messages forgotten: their links go.
    forgotten: Vec<At>,
    /// Chats whose saved buffer is out of date.
    dirty: HashSet<i64>,
    saved: Option<Instant>,
    /// The saved buffer was read (or is being read).
    opened: bool,
    /// The saved buffer is in `messages`.
    restored: bool,
    /// Deletes TDLib reported before the saved buffer was in: at a start,
    /// those made while the client was closed come first.
    early_deletes: Vec<(i64, Vec<i64>)>,
}

/// The most early deletes a buffer holds until it is restored.
const EARLY_DELETES: usize = 1000;

/// The messages this client has shown, per TDLib client.
#[derive(Default)]
pub struct Seen {
    buffers: HashMap<i32, Buffer>,
}

/// A change to keep: earlier text of an edited message, or a deleted one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Edited {
        chat_id: i64,
        message_id: i64,
        earlier: String,
    },
    Deleted {
        chat_id: i64,
        message: Box<Message>,
    },
}

/// What a message says: its text, or its media's caption.
fn shown(message: &Message) -> &str {
    message
        .media
        .as_ref()
        .map_or(message.text.as_str(), |media| media.caption.as_str())
}

/// Whether a message is one this module keeps a copy of.
fn keepable(message: &Message) -> bool {
    (!message.outgoing || message.expires.is_some())
        && message.service.is_none()
        && message.sending.is_none()
        && !message.deleted
        && message
            .media
            .as_ref()
            .is_none_or(|media| !media.secret && media.destruct.is_none())
}

/// A message's files, as TDLib numbers them this session.
fn parts(message: &Message) -> Vec<(Part, i32)> {
    let Some(media) = message.media.as_ref() else {
        return Vec::new();
    };
    std::iter::once((Part::File, media.file_id))
        .chain(media.thumb_file_id.map(|thumb| (Part::Thumb, thumb)))
        .filter(|(_, id)| *id > 0)
        .collect()
}

impl Buffer {
    fn index(&mut self, at: At, message: &Message) {
        let fetch = message.expires.is_some()
            && message
                .media
                .as_ref()
                .is_some_and(|media| media.size <= FETCH_LIMIT);
        for (part, file_id) in parts(message) {
            self.files.entry(file_id).or_default().push((at, part));
            self.wanted.push(Wanted {
                at,
                part,
                file_id,
                path: None,
                fetch,
            });
        }
    }

    fn unindex(&mut self, at: At, message: &Message) {
        for (part, file_id) in parts(message) {
            if let Some(owners) = self.files.get_mut(&file_id) {
                owners.retain(|owner| *owner != (at, part));
                if owners.is_empty() {
                    self.files.remove(&file_id);
                }
            }
        }
    }

    /// Forgets the oldest messages past the limit.
    fn trim(&mut self) {
        while self.order.len() > SEEN_LIMIT {
            let Some(old) = self.order.pop_front() else {
                break;
            };
            if let Some(message) = self.messages.remove(&old) {
                self.unindex(old, &message);
            }
            self.forgotten.push(old);
            self.dirty.insert(old.0);
        }
    }
}

impl Seen {
    fn buffer(&mut self, client_id: i32) -> &mut Buffer {
        self.buffers.entry(client_id).or_default()
    }

    /// The reply a remembered message had and `message`, the same one as
    /// TDLib has it now, lost: quoting a message since deleted.
    fn lost_reply(&mut self, client_id: i32, chat_id: i64, message: &Message) -> Option<Reply> {
        let id = message.id.parse::<i64>().ok()?;
        let old = self.buffer(client_id).messages.get(&(chat_id, id))?;
        let reply = old.reply.as_ref()?;
        Some(Reply {
            text: DELETED_REPLY.to_owned(),
            label: true,
            ..reply.clone()
        })
    }

    /// Remembers a message as shown.
    pub fn remember(&mut self, client_id: i32, chat_id: i64, message: &Message) {
        if !keepable(message) {
            return;
        }
        let Ok(id) = message.id.parse::<i64>() else {
            return;
        };
        let at = (chat_id, id);
        let buffer = self.buffer(client_id);
        // Told as seconds left: the time first worked out stays.
        let expires = buffer.messages.get(&at).and_then(|old| old.expires);
        let message = Message {
            expires: expires.or(message.expires),
            ..message.clone()
        };
        match buffer.messages.insert(at, message.clone()) {
            Some(old) if old == message => {}
            Some(old) => {
                buffer.unindex(at, &old);
                buffer.index(at, &message);
                buffer.dirty.insert(chat_id);
            }
            None => {
                buffer.order.push_back(at);
                buffer.index(at, &message);
                buffer.dirty.insert(chat_id);
                buffer.trim();
            }
        }
    }

    /// TDLib reports a file: one of a remembered message's, downloaded, is
    /// linked at the next `flush`. Never touches files itself (it runs on
    /// TDLib's update task).
    pub fn downloaded(&mut self, client_id: i32, file: &types::File) {
        if !file.local.is_downloading_completed || file.local.path.is_empty() {
            return;
        }
        let Some(buffer) = self.buffers.get_mut(&client_id) else {
            return;
        };
        for (at, part) in buffer.files.get(&file.id).into_iter().flatten() {
            buffer.wanted.push(Wanted {
                at: *at,
                part: *part,
                file_id: file.id,
                path: Some(file.local.path.clone()),
                fetch: false,
            });
        }
    }

    /// A message's text changed: the text it had, if it was shown and differs.
    pub fn edited(
        &mut self,
        client_id: i32,
        chat_id: i64,
        message_id: i64,
        text: &str,
    ) -> Option<Change> {
        let buffer = self.buffers.get_mut(&client_id)?;
        let message = buffer.messages.get_mut(&(chat_id, message_id))?;
        let shown = message
            .media
            .as_ref()
            .map_or(message.text.as_str(), |media| media.caption.as_str());
        if shown == text || shown.trim().is_empty() {
            return None;
        }
        let earlier = shown.to_owned();
        if let Some(media) = message.media.as_mut() {
            media.caption = text.to_owned();
        }
        // A media message's text is its caption, or a label without one.
        if message.text == earlier || message.media.is_none() {
            message.text = text.to_owned();
        }
        buffer.dirty.insert(chat_id);
        // The account knows what it wrote before.
        (!message.outgoing).then_some(Change::Edited {
            chat_id,
            message_id,
            earlier,
        })
    }

    /// Messages deleted: the ones this client had shown. One whose
    /// auto-delete timer is over by now is marked expired; the account's own
    /// stay for that only.
    pub fn deleted(&mut self, client_id: i32, chat_id: i64, ids: &[i64]) -> Vec<Change> {
        let buffer = self.buffer(client_id);
        if !buffer.restored {
            // Kept for when the saved buffer is in (`restore`).
            if buffer.early_deletes.len() < EARLY_DELETES {
                buffer.early_deletes.push((chat_id, ids.to_vec()));
            }
            return Vec::new();
        }
        let mut changes = Vec::new();
        let now = now().saturating_add(CLOCK_SLACK);
        for id in ids {
            let at = (chat_id, *id);
            let Some(message) = buffer.messages.remove(&at) else {
                continue;
            };
            buffer.unindex(at, &message);
            buffer.order.retain(|known| *known != at);
            buffer.dirty.insert(chat_id);
            let expired = message.expires.is_some_and(|expires| expires <= now);
            if message.outgoing && !expired {
                buffer.forgotten.push(at);
                continue;
            }
            changes.push(Change::Deleted {
                chat_id,
                message: Box::new(Message {
                    deleted: true,
                    expired,
                    ..message
                }),
            });
        }
        changes
    }

    /// Forgets a chat's remembered messages of the dates `goes` takes: what
    /// the person deletes on purpose is not kept.
    pub fn forget(&mut self, client_id: i32, chat_id: i64, goes: impl Fn(i32) -> bool) {
        let buffer = self.buffer(client_id);
        let gone: Vec<At> = buffer
            .messages
            .iter()
            .filter(|(at, message)| at.0 == chat_id && goes(message.date))
            .map(|(at, _)| *at)
            .collect();
        for at in gone {
            if let Some(message) = buffer.messages.remove(&at) {
                buffer.unindex(at, &message);
                buffer.order.retain(|known| *known != at);
                buffer.forgotten.push(at);
                buffer.dirty.insert(chat_id);
            }
        }
    }

    /// Puts messages read from the saved buffer behind the ones remembered
    /// since; the oldest past the limit are forgotten.
    /// Returns the deletes reported early, now applied, and the earlier texts
    /// of messages a page showed edited while the buffer was being read.
    fn restore(&mut self, client_id: i32, saved: Vec<(i64, Vec<Message>)>) -> Vec<Change> {
        let mut changes = self.edited_since(client_id, &saved);
        self.restore_saved(client_id, saved);
        let buffer = self.buffer(client_id);
        buffer.restored = true;
        let early = std::mem::take(&mut buffer.early_deletes);
        changes.extend(
            early
                .into_iter()
                .flat_map(|(chat_id, ids)| self.deleted(client_id, chat_id, &ids)),
        );
        changes
    }

    /// What saved messages said that have been remembered with another text
    /// since: `edited` had nothing to compare them with.
    fn edited_since(&mut self, client_id: i32, saved: &[(i64, Vec<Message>)]) -> Vec<Change> {
        let buffer = self.buffer(client_id);
        let mut changes = Vec::new();
        for (chat_id, messages) in saved {
            for old in messages {
                let Ok(message_id) = old.id.parse::<i64>() else {
                    continue;
                };
                let Some(now) = buffer.messages.get(&(*chat_id, message_id)) else {
                    continue;
                };
                let earlier = shown(old);
                if now.edited
                    && !now.outgoing
                    && earlier != shown(now)
                    && !earlier.trim().is_empty()
                {
                    changes.push(Change::Edited {
                        chat_id: *chat_id,
                        message_id,
                        earlier: earlier.to_owned(),
                    });
                }
            }
        }
        changes
    }

    fn restore_saved(&mut self, client_id: i32, saved: Vec<(i64, Vec<Message>)>) {
        let buffer = self.buffer(client_id);
        let mut older: Vec<(i32, i64, At, Message)> = Vec::new();
        for (chat_id, messages) in saved {
            for message in messages {
                let Ok(id) = message.id.parse::<i64>() else {
                    continue;
                };
                let at = (chat_id, id);
                if !buffer.messages.contains_key(&at) && keepable(&message) {
                    older.push((message.date, id, at, message));
                }
            }
        }
        older.sort_by_key(|(date, id, _, _)| (*date, *id));
        older.dedup_by_key(|(_, _, at, _)| *at);
        for (_, _, at, message) in older.into_iter().rev() {
            buffer.order.push_front(at);
            buffer.messages.insert(at, message);
        }
        buffer.trim();
    }
}

fn seen_dir(account_dir: &Path) -> PathBuf {
    account_dir.join("history").join("seen")
}

fn seen_path(account_dir: &Path, chat_id: i64) -> PathBuf {
    seen_dir(account_dir).join(format!("{chat_id}.json"))
}

pub(crate) fn files_dir(account_dir: &Path) -> PathBuf {
    account_dir.join("history").join("files")
}

fn link_path(account_dir: &Path, (chat_id, message_id): At, part: Part) -> PathBuf {
    files_dir(account_dir).join(match part {
        Part::File => format!("{chat_id}_{message_id}.bin"),
        Part::Thumb => format!("{chat_id}_{message_id}_thumb.bin"),
    })
}

/// The message a link file is for, from its name.
pub(crate) fn link_owner(name: &str) -> Option<At> {
    let stem = name.strip_suffix(".bin")?;
    let stem = stem.strip_suffix("_thumb").unwrap_or(stem);
    // Chat ids may be negative; the message id follows the last '_'.
    let (chat, message) = stem.rsplit_once('_')?;
    Some((chat.parse().ok()?, message.parse().ok()?))
}

/// The negative id a deleted message's file is kept under.
fn kept_id((chat_id, message_id): At, part: Part) -> i32 {
    match part {
        Part::File => kept_file_id(chat_id, message_id),
        // Any other number than the message's own id: it hashes apart.
        Part::Thumb => kept_file_id(chat_id, -message_id),
    }
}

/// A hard link where the file system allows one, else a copy of a file up
/// to `COPY_LIMIT`.
fn link_or_copy(account_dir: &Path, from: &Path, to: &Path) -> std::io::Result<()> {
    // Gone already (TDLib deleted it): an earlier link stays.
    let size = std::fs::metadata(from)?.len();
    if let Some(dir) = to.parent() {
        make_inside(account_dir, dir)?;
    }
    let _ = std::fs::remove_file(to);
    if std::fs::hard_link(from, to).is_ok() {
        return Ok(());
    }
    if size > COPY_LIMIT {
        return Err(std::io::Error::other("too large to copy"));
    }
    std::fs::copy(from, to).map(|_| ())
}

/// Moves a file, copying it where the file system cannot rename across.
fn move_file(account_dir: &Path, from: &Path, to: &Path) -> bool {
    if !from.exists() {
        return false;
    }
    if let Some(dir) = to.parent() {
        if make_inside(account_dir, dir).is_err() {
            return false;
        }
    }
    std::fs::rename(from, to).is_ok()
        || (std::fs::copy(from, to).is_ok() && std::fs::remove_file(from).is_ok())
}

/// Reads an account's saved buffer once per TDLib client, and drops links
/// of messages it no longer has. Called before the first page and poll.
pub async fn open(seen: &Mutex<Seen>, account_dir: &Path, client_id: i32) {
    {
        let mut seen = seen.lock().expect("history");
        let buffer = seen.buffer(client_id);
        if buffer.opened {
            return;
        }
        buffer.opened = true;
    }
    let dir = seen_dir(account_dir);
    let saved = blocking(move || {
        std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let name = entry.file_name().into_string().ok()?;
                let chat_id = name.strip_suffix(".json")?.parse::<i64>().ok()?;
                let text = std::fs::read_to_string(entry.path()).ok()?;
                Some((chat_id, serde_json::from_str::<Vec<Message>>(&text).ok()?))
            })
            .collect::<Vec<_>>()
    })
    .await;
    let early = seen.lock().expect("history").restore(client_id, saved);
    if !early.is_empty() {
        persist(account_dir, client_id, early).await;
    }
    let dir = files_dir(account_dir);
    let names = blocking(move || {
        std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .filter_map(|entry| entry.file_name().into_string().ok())
            .collect::<Vec<_>>()
    })
    .await;
    let stale = {
        let seen = seen.lock().expect("history");
        let known = seen.buffers.get(&client_id).map(|buffer| &buffer.messages);
        names
            .into_iter()
            .filter(|name| {
                link_owner(name).is_none_or(|at| known.is_none_or(|known| !known.contains_key(&at)))
            })
            .collect::<Vec<_>>()
    };
    if !stale.is_empty() {
        let dir = files_dir(account_dir);
        blocking(move || {
            for name in stale {
                let _ = std::fs::remove_file(dir.join(name));
            }
        })
        .await;
    }
}

/// A page of history was shown: its incoming messages are remembered. One
/// remembered with another text was edited while this client was closed
/// (TDLib told nothing of it): its earlier text is kept, as a live edit's.
/// One remembered as a reply that comes without it now replied to a message
/// deleted for everyone (TDLib then drops the reply): it keeps quoting it,
/// as deleted, as Telegram's apps do.
pub async fn remember_page(
    seen: &Mutex<Seen>,
    account_dir: &Path,
    client_id: i32,
    chat_id: i64,
    page: &mut [Message],
) {
    open(seen, account_dir, client_id).await;
    let changes = {
        let mut seen = seen.lock().expect("history");
        let mut changes = Vec::new();
        for message in page.iter_mut() {
            if message.reply.is_none() {
                message.reply = seen.lost_reply(client_id, chat_id, message);
            }
            if message.edited {
                if let Ok(id) = message.id.parse::<i64>() {
                    let shown = message
                        .media
                        .as_ref()
                        .map_or(message.text.as_str(), |media| media.caption.as_str());
                    changes.extend(seen.edited(client_id, chat_id, id, shown));
                }
            }
            seen.remember(client_id, chat_id, message);
        }
        changes
    };
    if !changes.is_empty() {
        persist(account_dir, client_id, changes).await;
    }
}

/// What a flush has to do, taken from the buffer under its lock.
struct Work {
    wanted: Vec<Wanted>,
    forgotten: Vec<At>,
    save: Vec<(i64, Vec<Message>)>,
}

fn take_work(seen: &Mutex<Seen>, client_id: i32) -> Work {
    let mut seen = seen.lock().expect("history");
    let buffer = seen.buffer(client_id);
    let due = buffer
        .saved
        .is_none_or(|saved| saved.elapsed() >= SAVE_EVERY);
    let save = if due && !buffer.dirty.is_empty() {
        buffer.saved = Some(Instant::now());
        let dirty = std::mem::take(&mut buffer.dirty);
        let mut by_chat: HashMap<i64, Vec<Message>> =
            dirty.iter().map(|chat| (*chat, Vec::new())).collect();
        for at in &buffer.order {
            if let (Some(list), Some(message)) = (by_chat.get_mut(&at.0), buffer.messages.get(at)) {
                list.push(message.clone());
            }
        }
        by_chat.into_iter().collect()
    } else {
        Vec::new()
    };
    // One remembered again since it was forgotten keeps its link.
    let mut forgotten = std::mem::take(&mut buffer.forgotten);
    forgotten.retain(|at| !buffer.messages.contains_key(at));
    // A forgotten message's file is not linked any more.
    let mut wanted = std::mem::take(&mut buffer.wanted);
    wanted.retain(|item| !forgotten.contains(&item.at));
    Work {
        wanted,
        forgotten,
        save,
    }
}

/// The poll's turn: drops links of forgotten messages, links files now on
/// the device, saves edits and deletes (moving a deleted message's files
/// into `kept/`), and writes the parts of the buffer that changed.
pub async fn flush(seen: &Mutex<Seen>, account_dir: &Path, client_id: i32, changes: Vec<Change>) {
    let work = take_work(seen, client_id);
    if !work.forgotten.is_empty() {
        let paths = work
            .forgotten
            .iter()
            .flat_map(|at| [Part::File, Part::Thumb].map(|part| link_path(account_dir, *at, part)))
            .collect::<Vec<_>>();
        blocking(move || {
            for path in paths {
                let _ = std::fs::remove_file(path);
            }
        })
        .await;
    }
    link(account_dir, client_id, work.wanted).await;
    if !changes.is_empty() {
        persist(account_dir, client_id, changes).await;
    }
    if !work.save.is_empty() {
        save(account_dir, work.save).await;
    }
}

/// Writes what is pending now, however recently the buffer was saved:
/// the client is closing, and what it has shown since must outlast it.
pub async fn save_now(
    seen: &Mutex<Seen>,
    account_dir: &Path,
    client_id: i32,
    changes: Vec<Change>,
) {
    seen.lock().expect("history").buffer(client_id).saved = None;
    flush(seen, account_dir, client_id, changes).await;
}

/// Writes chats' parts of the buffer; a chat with none left loses its file.
async fn save(account_dir: &Path, chats: Vec<(i64, Vec<Message>)>) {
    let writes = chats
        .into_iter()
        .map(|(chat_id, messages)| {
            let json = (!messages.is_empty())
                .then(|| serde_json::to_string(&messages).ok())
                .flatten();
            (seen_path(account_dir, chat_id), json)
        })
        .collect::<Vec<_>>();
    let (account, dir) = (account_dir.to_owned(), seen_dir(account_dir));
    blocking(move || {
        let _ = make_inside(&account, &dir);
        for (path, json) in writes {
            let _ = match json {
                Some(json) => std::fs::write(path, json),
                None => std::fs::remove_file(path),
            };
        }
    })
    .await;
}

/// Links remembered messages' files that are on the device. A file TDLib
/// did not report is asked for (`getFile`); only one that goes with its
/// message at a set time is downloaded.
async fn link(account_dir: &Path, client_id: i32, wanted: Vec<Wanted>) {
    if wanted.is_empty() {
        return;
    }
    // Reported downloads replace what is there; an asked file only fills a
    // gap.
    let targets = wanted
        .iter()
        .map(|item| {
            (
                link_path(account_dir, item.at, item.part),
                item.path.is_some(),
            )
        })
        .collect::<Vec<_>>();
    let missing = blocking(move || {
        targets
            .into_iter()
            .map(|(path, reported)| reported || !path.exists())
            .collect::<Vec<_>>()
    })
    .await;
    let mut jobs = Vec::new();
    for (mut item, needed) in wanted.into_iter().zip(missing) {
        if !needed {
            continue;
        }
        if item.path.is_none() {
            let Ok(enums::File::File(file)) = functions::get_file(item.file_id, client_id).await
            else {
                continue;
            };
            if !file.local.is_downloading_completed || file.local.path.is_empty() {
                if item.fetch && file.local.can_be_downloaded {
                    // In the background: `downloaded` hears when it is here.
                    let _ = functions::download_file(item.file_id, 1, 0, 0, false, client_id).await;
                }
                continue;
            }
            item.path = Some(file.local.path);
        }
        if let Some(path) = item.path {
            jobs.push((
                PathBuf::from(path),
                link_path(account_dir, item.at, item.part),
            ));
        }
    }
    if jobs.is_empty() {
        return;
    }
    let account = account_dir.to_owned();
    blocking(move || {
        for (from, to) in jobs {
            let _ = link_or_copy(&account, &from, &to);
        }
    })
    .await;
}

/// One chat's kept changes, as saved.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Record {
    /// Earlier texts of edited messages, oldest first, by message id.
    #[serde(default)]
    edits: HashMap<String, Vec<String>>,
    /// Deleted messages as last received.
    #[serde(default)]
    deleted: Vec<Message>,
}

fn record_path(account_dir: &Path, chat_id: i64) -> PathBuf {
    account_dir.join("history").join(format!("{chat_id}.json"))
}

async fn read(account_dir: &Path, chat_id: i64) -> Record {
    let path = record_path(account_dir, chat_id);
    blocking(move || std::fs::read_to_string(path).ok())
        .await
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

async fn write(account_dir: &Path, chat_id: i64, record: &Record) {
    let path = record_path(account_dir, chat_id);
    if record.edits.is_empty() && record.deleted.is_empty() {
        blocking(move || {
            let _ = std::fs::remove_file(path);
        })
        .await;
        return;
    }
    let Ok(json) = serde_json::to_string(record) else {
        return;
    };
    let account = account_dir.to_owned();
    let _ = blocking(move || -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            make_inside(&account, dir)?;
        }
        std::fs::write(path, json)
    })
    .await;
}

/// A deleted message's files: its links move into `kept/` under negative
/// ids, which the page loads as it loads kept secret media. A file that
/// was not on the device is dropped (TDLib's id is this session's only):
/// the bubble keeps its blurred preview. A photo whose full file is gone
/// shows its preview size instead.
async fn keep_files(account_dir: &Path, chat_id: i64, message: &mut Message) {
    let Some(media) = message.media.as_mut() else {
        return;
    };
    let Ok(message_id) = message.id.parse::<i64>() else {
        return;
    };
    let at = (chat_id, message_id);
    let moves = [Part::File, Part::Thumb].map(|part| {
        (
            link_path(account_dir, at, part),
            kept_path(account_dir, kept_id(at, part)),
        )
    });
    let account = account_dir.to_owned();
    let [file, thumb] =
        blocking(move || moves.map(|(from, to)| move_file(&account, &from, &to))).await;
    let thumb = (thumb && media.thumb_file_id.is_some()).then(|| kept_id(at, Part::Thumb));
    match (file, thumb) {
        (true, thumb) => {
            media.file_id = kept_id(at, Part::File);
            media.thumb_file_id = thumb;
        }
        (false, Some(thumb)) if media.kind == MediaKind::Photo => {
            media.file_id = thumb;
            media.thumb_file_id = None;
        }
        (false, thumb) => {
            media.file_id = 0;
            media.thumb_file_id = thumb;
        }
    }
}

/// Saves kept changes in their chats' records.
pub async fn persist(account_dir: &Path, client_id: i32, changes: Vec<Change>) {
    let mut by_chat: HashMap<i64, Vec<Change>> = HashMap::new();
    for change in changes {
        let chat_id = match &change {
            Change::Edited { chat_id, .. } | Change::Deleted { chat_id, .. } => *chat_id,
        };
        by_chat.entry(chat_id).or_default().push(change);
    }
    for (chat_id, changes) in by_chat {
        let mut record = read(account_dir, chat_id).await;
        let mut deleted = Vec::new();
        for change in changes {
            match change {
                Change::Edited {
                    message_id,
                    earlier,
                    ..
                } => {
                    let texts = record.edits.entry(message_id.to_string()).or_default();
                    if texts.last() != Some(&earlier) {
                        texts.push(earlier);
                    }
                }
                Change::Deleted { message, .. } => {
                    if !record.deleted.iter().any(|known| known.id == message.id) {
                        let mut message = *message;
                        keep_files(account_dir, chat_id, &mut message).await;
                        deleted.push(message);
                    }
                }
            }
        }
        // Names TDLib's update loop could not add (a live message's author).
        if deleted.iter().any(|message| {
            message
                .sender
                .as_ref()
                .is_some_and(|sender| sender.name.is_empty())
        }) {
            enrich::enrich(&mut deleted, chat_id, client_id).await;
        }
        record.deleted.extend(deleted);
        write(account_dir, chat_id, &record).await;
    }
}

/// Puts a chat's kept changes into a page of history (oldest first):
/// earlier texts on edited messages, and deleted messages in their place.
/// `newest` says the page is the chat's newest, so deleted messages after
/// its last one belong to it too.
pub async fn merge(
    account_dir: &Path,
    chat_id: i64,
    page: Vec<Message>,
    newest: bool,
) -> Vec<Message> {
    let record = read(account_dir, chat_id).await;
    apply(record, page, newest)
}

fn apply(record: Record, mut page: Vec<Message>, newest: bool) -> Vec<Message> {
    if record.edits.is_empty() && record.deleted.is_empty() {
        return page;
    }
    for message in &mut page {
        if let Some(earlier) = record.edits.get(&message.id) {
            message.earlier = earlier.clone();
        }
    }
    let id = |message: &Message| message.id.parse::<i64>().unwrap_or(0);
    let (Some(low), Some(high)) = (page.first().map(id), page.last().map(id)) else {
        return page;
    };
    let known: HashSet<String> = page.iter().map(|message| message.id.clone()).collect();
    page.extend(record.deleted.into_iter().filter(|message| {
        let at = id(message);
        !known.contains(&message.id) && at > low && (newest || at < high)
    }));
    page.sort_by_key(id);
    page
}

/// A chat's deleted messages this client kept, newest first.
fn newest_first(mut deleted: Vec<Message>) -> Vec<Message> {
    deleted.sort_by_key(|message| std::cmp::Reverse(message.id.parse::<i64>().unwrap_or(0)));
    deleted
}

/// The kept files a record's deleted messages point at.
fn kept_files(deleted: &[Message]) -> Vec<i32> {
    deleted
        .iter()
        .filter_map(|message| message.media.as_ref())
        .flat_map(|media| [Some(media.file_id), media.thumb_file_id])
        .flatten()
        .filter(|id| *id < 0)
        .collect()
}

impl Client {
    /// The messages Telegram deleted in a chat that this client kept,
    /// newest first, with their authors' names.
    /// Saves what others edited and deleted up to now, as the page's poll
    /// does (`storage.rs`, before a clearing).
    pub(crate) async fn keep_changes(&self, id: &str, client_id: i32) {
        let account_dir = self.root.join(id);
        open(&self.shared.history, &account_dir, client_id).await;
        let changes = crate::live::take_kept(&self.shared, client_id);
        flush(&self.shared.history, &account_dir, client_id, changes).await;
    }

    /// The remembered messages with an auto-delete timer: Telegram drops
    /// their files with them, so the links stay.
    pub(crate) fn timed_messages(&self, client_id: i32) -> HashSet<(i64, i64)> {
        let seen = self.shared.history.lock().expect("history");
        let Some(buffer) = seen.buffers.get(&client_id) else {
            return HashSet::new();
        };
        buffer
            .messages
            .iter()
            .filter(|(_, message)| message.expires.is_some())
            .map(|(at, _)| *at)
            .collect()
    }

    pub async fn deleted_messages(&self, id: &str, chat_id: &str) -> Result<Vec<Message>, String> {
        let client_id = self.ready_client(id)?;
        valid_account_id(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let mut deleted = read(&self.root.join(id), td_chat_id).await.deleted;
        enrich::enrich(&mut deleted, td_chat_id, client_id).await;
        Ok(newest_first(deleted))
    }

    /// Forgets a chat's kept deleted messages and their files. Earlier
    /// texts of edited messages stay. Returns how many went.
    pub async fn clear_deleted(&self, id: &str, chat_id: &str) -> Result<usize, String> {
        self.ready_client(id)?;
        valid_account_id(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let account_dir = self.root.join(id);
        let mut record = read(&account_dir, td_chat_id).await;
        let deleted = std::mem::take(&mut record.deleted);
        let files = kept_files(&deleted)
            .into_iter()
            .map(|file_id| kept_path(&account_dir, file_id))
            .collect::<Vec<_>>();
        write(&account_dir, td_chat_id, &record).await;
        blocking(move || {
            for path in files {
                let _ = std::fs::remove_file(path);
            }
        })
        .await;
        Ok(deleted.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::Media;

    fn message(id: &str, text: &str, outgoing: bool) -> Message {
        Message {
            id: id.into(),
            text: text.into(),
            outgoing,
            date: 1,
            ..Message::default()
        }
    }

    fn photo(id: &str, file_id: i32, thumb: Option<i32>) -> Message {
        Message {
            media: Some(Media {
                kind: MediaKind::Photo,
                file_id,
                thumb_file_id: thumb,
                mini: Some("mini".into()),
                width: 800,
                height: 600,
                duration: 0,
                name: String::new(),
                mime: "image/jpeg".into(),
                size: 4,
                caption: String::new(),
                secret: false,
                spoiler: false,
                destruct: None,
                kept: false,
                destroyed: false,
                waveform: Vec::new(),
                set_id: None,
                listened: false,
            }),
            ..message(id, "Photo", false)
        }
    }

    /// A fresh account directory under the system's temporary one.
    fn account_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("crm-chat-history-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("account dir");
        dir
    }

    #[test]
    fn what_ends_after_the_removal_does_not_bring_the_account_back() {
        let dir = account_dir("removed");
        let from = dir.with_extension("download");
        std::fs::write(&from, b"photo").expect("a download");
        let to = files_dir(&dir).join("1");
        link_or_copy(&dir, &from, &to).expect("kept");
        std::fs::remove_dir_all(&dir).expect("removed");
        assert!(link_or_copy(&dir, &from, &to).is_err());
        assert!(!move_file(&dir, &from, &to));
        let media = crm_chat_core::LinkMedia::default();
        assert!(block_on(crate::linked::save(&dir, 1, 2, &media)).is_err());
        assert!(!dir.exists());
        let _ = std::fs::remove_file(from);
    }

    fn block_on<F: std::future::Future>(future: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("runtime")
            .block_on(future)
    }

    #[test]
    fn an_edit_of_a_shown_message_keeps_its_earlier_text() {
        let mut seen = Seen::default();
        seen.remember(1, 7, &message("10", "first", false));
        assert_eq!(
            seen.edited(1, 7, 10, "second"),
            Some(Change::Edited {
                chat_id: 7,
                message_id: 10,
                earlier: "first".into()
            })
        );
        // The next edit keeps the second text.
        assert!(matches!(
            seen.edited(1, 7, 10, "third"),
            Some(Change::Edited { earlier, .. }) if earlier == "second"
        ));
        assert_eq!(seen.edited(1, 7, 10, "third"), None);
    }

    #[test]
    fn own_messages_are_not_kept_and_secret_chats_are() {
        let mut seen = Seen::default();
        seen.remember(1, 7, &message("10", "mine", true));
        seen.remember(1, -2_000_000_000_001, &message("11", "secret", false));
        assert_eq!(seen.edited(1, 7, 10, "changed"), None);
        assert!(seen.restore(1, Vec::new()).is_empty());
        assert_eq!(seen.deleted(1, -2_000_000_000_001, &[11]).len(), 1);
    }

    #[test]
    fn a_message_whose_timer_ran_out_is_kept_and_marked_expired() {
        let timed = |id: &str, outgoing: bool, left: i32| Message {
            expires: Some(now() + left),
            ..message(id, "timed", outgoing)
        };
        let mut seen = Seen::default();
        seen.restore(1, Vec::new());
        for outgoing in [false, true] {
            let id = if outgoing { "11" } else { "10" };
            seen.remember(1, 7, &timed(id, outgoing, 0));
            // Shown again: the time first worked out stays.
            seen.remember(1, 7, &timed(id, outgoing, 5_000));
        }
        seen.remember(1, 7, &timed("20", false, 5_000));
        seen.remember(1, 7, &timed("21", true, 5_000));
        assert_eq!(seen.edited(1, 7, 11, "changed"), None, "its own edit");
        let kept = seen
            .deleted(1, 7, &[10, 11, 20, 21])
            .into_iter()
            .map(|change| match change {
                Change::Deleted { message, .. } => {
                    assert!(message.deleted);
                    (message.id, message.text, message.expired)
                }
                Change::Edited { .. } => panic!("nothing was edited"),
            })
            .collect::<Vec<_>>();
        // Deleted before its time: by hand. Its own such message goes.
        assert_eq!(
            kept,
            [
                ("10".to_owned(), "timed".to_owned(), true),
                ("11".to_owned(), "changed".to_owned(), true),
                ("20".to_owned(), "timed".to_owned(), false),
            ]
        );
        assert_eq!(seen.buffers[&1].forgotten, [(7, 21)]);
    }

    /// TDLib gives a service message the chat's timer too, and drops it like
    /// any other: the line goes, and nothing is kept or marked.
    #[test]
    fn a_grey_line_whose_timer_ran_out_goes_unmarked() {
        let sent = |id: i64, content: serde_json::Value| {
            let message = serde_json::from_value(serde_json::json!({
                "@type": "message", "id": id, "chat_id": 7,
                "sender_id": {"@type": "messageSenderUser", "user_id": 42},
                "is_outgoing": false, "is_pinned": false, "is_from_offline": false,
                "can_be_saved": true, "has_timestamped_media": false,
                "is_channel_post": false, "is_paid_star_suggested_post": false,
                "is_paid_gram_suggested_post": false, "contains_unread_mention": false,
                "contains_unread_poll_votes": false, "date": 1_700_000_000, "edit_date": 0,
                "unread_reactions": [], "self_destruct_in": 0.0, "auto_delete_in": 0.5,
                "via_bot_user_id": 0, "sender_business_bot_user_id": 0,
                "sender_boost_count": 0, "sender_tag": "", "paid_message_star_count": 0,
                "author_signature": "", "media_album_id": "0", "effect_id": "0",
                "summary_language_code": "", "content": content,
                "ephemeral_message_id": 0, "chat_instance": "0"
            }));
            crate::message_from_td(message.expect("TDLib message"))
        };
        let line = sent(
            10,
            serde_json::json!({"@type": "messageChatSetMessageAutoDeleteTime",
                "message_auto_delete_time": 86_400, "from_user_id": 0}),
        );
        let text = sent(
            11,
            serde_json::json!({"@type": "messageText",
                "text": {"@type": "formattedText", "text": "hi", "entities": []}}),
        );
        assert!(line.service.is_some() && line.expires.is_some());
        let mut seen = Seen::default();
        seen.restore(1, Vec::new());
        seen.remember(1, 7, &line);
        seen.remember(1, 7, &text);
        let kept = seen.deleted(1, 7, &[10, 11]);
        let [Change::Deleted { message, .. }] = kept.as_slice() else {
            panic!("only the text is kept: {kept:?}");
        };
        assert!(message.id == "11" && message.expired);
    }

    #[test]
    fn a_file_with_a_timer_is_asked_to_download() {
        let fetched = |expires: Option<i32>, large: bool| {
            let mut message = Message {
                expires,
                ..photo("10", 31, None)
            };
            if large {
                message.media.as_mut().expect("media").size = i32::MAX.into();
            }
            let mut seen = Seen::default();
            seen.remember(1, 7, &message);
            seen.buffers[&1].wanted[0].fetch
        };
        assert!(fetched(Some(5), false));
        assert!(!fetched(Some(5), true));
        assert!(!fetched(None, false));
    }

    #[test]
    fn a_deleted_message_returns_to_its_place_marked_deleted() {
        let mut seen = Seen::default();
        assert!(seen.restore(1, Vec::new()).is_empty());
        seen.remember(1, 7, &message("20", "gone", false));
        let changes = seen.deleted(1, 7, &[20]);
        let Some(Change::Deleted { message: kept, .. }) = changes.into_iter().next() else {
            panic!("expected a deleted message");
        };
        assert!(kept.deleted);
        let record = Record {
            edits: [("10".to_owned(), vec!["before".to_owned()])].into(),
            deleted: vec![*kept],
        };
        let page = apply(
            record,
            vec![message("10", "after", false), message("30", "later", false)],
            false,
        );
        let ids = page.iter().map(|m| m.id.as_str()).collect::<Vec<_>>();
        assert_eq!(ids, ["10", "20", "30"]);
        assert_eq!(page[0].earlier, ["before"]);
        assert!(page[1].deleted);
    }

    #[test]
    fn a_delete_reported_before_the_saved_buffer_is_in_keeps_the_message() {
        let mut seen = Seen::default();
        // At a start TDLib tells of a delete made while the client was
        // closed before the saved buffer is read.
        assert!(seen.deleted(1, 7, &[20]).is_empty());
        let changes = seen.restore(1, vec![(7, vec![message("20", "gone", false)])]);
        assert!(matches!(
            changes.as_slice(),
            [Change::Deleted { chat_id: 7, message }] if message.deleted && message.text == "gone"
        ));
        assert!(seen.deleted(1, 7, &[20]).is_empty(), "kept once");
    }

    #[test]
    fn an_edit_shown_before_the_saved_buffer_is_in_keeps_the_earlier_text() {
        let mut seen = Seen::default();
        // The poll is still reading the saved buffer when a page comes with
        // a message edited while the client was closed.
        let after = Message {
            edited: true,
            ..message("10", "after", false)
        };
        assert_eq!(seen.edited(1, 7, 10, "after"), None);
        seen.remember(1, 7, &after);
        seen.remember(1, 7, &message("11", "as it was", false));
        let saved = vec![
            message("10", "before", false),
            message("11", "as it was", false),
        ];
        assert_eq!(
            seen.restore(1, vec![(7, saved)]),
            [Change::Edited {
                chat_id: 7,
                message_id: 10,
                earlier: "before".into()
            }]
        );
    }

    #[test]
    fn each_account_forgets_its_own_oldest_messages() {
        let mut seen = Seen::default();
        seen.restore(1, Vec::new());
        seen.restore(2, Vec::new());
        for id in 0..=SEEN_LIMIT {
            seen.remember(1, 7, &message(&id.to_string(), "text", false));
        }
        seen.remember(2, 7, &message("0", "other account", false));
        assert!(seen.deleted(1, 7, &[0]).is_empty(), "the oldest went");
        assert_eq!(seen.deleted(1, 7, &[1]).len(), 1);
        assert_eq!(seen.deleted(2, 7, &[0]).len(), 1);
        let buffer = seen.buffers.get(&1).expect("buffer");
        assert_eq!(buffer.forgotten, [(7, 0)]);
    }

    #[test]
    fn an_edit_made_while_closed_keeps_its_earlier_text() {
        let dir = account_dir("closed-edit");
        block_on(async {
            let seen = Mutex::new(Seen::default());
            remember_page(&seen, &dir, 1, 7, &mut [message("10", "before", false)]).await;
            save_now(&seen, &dir, 1, Vec::new()).await;

            // Reopened: TDLib's page has the new text, and no update came.
            let after = Mutex::new(Seen::default());
            let edited = Message {
                edited: true,
                ..message("10", "after", false)
            };
            remember_page(
                &after,
                &dir,
                2,
                7,
                std::slice::from_mut(&mut edited.clone()),
            )
            .await;
            let page = merge(&dir, 7, vec![edited], true).await;
            assert_eq!(page[0].earlier, ["before"]);
        });
    }

    #[test]
    fn a_reply_whose_message_was_deleted_keeps_quoting_it() {
        let dir = account_dir("lost-reply");
        block_on(async {
            let seen = Mutex::new(Seen::default());
            let reply = Message {
                reply: Some(Reply {
                    message_id: "9".into(),
                    text: "the question".into(),
                    chat_id: String::new(),
                    sender: "Ann".into(),
                    sender_id: String::new(),
                    label: false,
                    quoted: false,
                }),
                ..message("10", "the answer", false)
            };
            remember_page(&seen, &dir, 1, 7, &mut [reply]).await;
            // The question deleted for everyone: TDLib drops the reply.
            let mut page = [message("10", "the answer", false)];
            remember_page(&seen, &dir, 1, 7, &mut page).await;
            let kept = page[0].reply.as_ref().expect("still a reply");
            assert_eq!(kept.message_id, "9");
            assert_eq!(kept.text, DELETED_REPLY);
            // And it stays so the next time.
            let mut again = [message("10", "the answer", false)];
            remember_page(&seen, &dir, 1, 7, &mut again).await;
            assert!(again[0].reply.is_some());
        });
    }

    #[test]
    fn the_seen_buffer_outlasts_a_restart() {
        let dir = account_dir("restart");
        block_on(async {
            let seen = Mutex::new(Seen::default());
            open(&seen, &dir, 1).await;
            remember_page(
                &seen,
                &dir,
                1,
                -100,
                &mut [
                    message("1048576", "kept", false),
                    message("2097152", "mine", true),
                ],
            )
            .await;
            seen.lock().expect("history").remember(
                1,
                42,
                &message("3145728", "in another chat", false),
            );
            flush(&seen, &dir, 1, Vec::new()).await;

            // A new process: another TDLib client id, the same directory.
            let after = Mutex::new(Seen::default());
            open(&after, &dir, 5).await;
            // Remembered again since the restart: this copy is newer.
            after
                .lock()
                .expect("history")
                .remember(5, 42, &message("3145728", "fresher", false));
            let mut deleted =
                after
                    .lock()
                    .expect("history")
                    .deleted(5, -100, &[1_048_576, 2_097_152]);
            assert_eq!(deleted.len(), 1, "only the other side's message is kept");
            let Some(Change::Deleted { message, .. }) = deleted.pop() else {
                panic!("expected a deleted message");
            };
            assert_eq!(message.text, "kept");
            assert!(message.deleted);
            let changes = after.lock().expect("history").deleted(5, 42, &[3_145_728]);
            assert!(matches!(
                changes.as_slice(),
                [Change::Deleted { message, .. }] if message.text == "fresher"
            ));
        });
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_deleted_messages_file_moves_into_kept() {
        let dir = account_dir("files");
        let tdlib_file = dir.join("files").join("photo_1.jpg");
        std::fs::create_dir_all(tdlib_file.parent().expect("parent")).expect("files dir");
        std::fs::write(&tdlib_file, b"jpeg").expect("photo");
        block_on(async {
            let seen = Mutex::new(Seen::default());
            remember_page(&seen, &dir, 1, 7, &mut [photo("1048576", 31, Some(30))]).await;
            // TDLib reports the photo downloaded; its preview never was.
            let reported = types::File {
                id: 31,
                size: 4,
                expected_size: 4,
                local: types::LocalFile {
                    path: tdlib_file.to_string_lossy().into_owned(),
                    can_be_downloaded: true,
                    can_be_deleted: true,
                    is_downloading_active: false,
                    is_downloading_completed: true,
                    download_offset: 0,
                    downloaded_prefix_size: 4,
                    downloaded_size: 4,
                },
                remote: types::RemoteFile::default(),
            };
            {
                let mut seen = seen.lock().expect("history");
                seen.downloaded(1, &reported);
                // A file no remembered message has is not linked.
                seen.downloaded(
                    1,
                    &types::File {
                        id: 99,
                        ..reported.clone()
                    },
                );
                // Drop the asks for files TDLib never reported: getFile
                // needs a TDLib client, which a test does not have.
                for buffer in seen.buffers.values_mut() {
                    buffer.wanted.retain(|wanted| wanted.path.is_some());
                }
            }
            flush(&seen, &dir, 1, Vec::new()).await;
            let linked = link_path(&dir, (7, 1_048_576), Part::File);
            assert_eq!(std::fs::read(&linked).expect("linked"), b"jpeg");

            // Telegram deletes the message, and TDLib its file.
            std::fs::remove_file(&tdlib_file).expect("TDLib's copy");
            let changes = seen.lock().expect("history").deleted(1, 7, &[1_048_576]);
            persist(&dir, 1, changes).await;
            assert!(!linked.exists());
            let record = read(&dir, 7).await;
            let media = record.deleted[0].media.as_ref().expect("media");
            assert_eq!(media.file_id, kept_file_id(7, 1_048_576));
            assert_eq!(
                media.thumb_file_id, None,
                "the preview was never on the device"
            );
            assert_eq!(
                std::fs::read(kept_path(&dir, media.file_id)).expect("kept"),
                b"jpeg"
            );
            assert_eq!(kept_files(&record.deleted), [media.file_id]);
        });
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_deleted_file_that_was_not_on_the_device_is_dropped() {
        let dir = account_dir("not-downloaded");
        block_on(async {
            let mut message = Message {
                deleted: true,
                ..photo("1048576", 31, Some(30))
            };
            keep_files(&dir, 7, &mut message).await;
            let media = message.media.expect("media");
            assert_eq!((media.file_id, media.thumb_file_id), (0, None));
            assert_eq!(media.mini.as_deref(), Some("mini"));
        });
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn links_of_forgotten_messages_go_at_the_next_start() {
        let dir = account_dir("stale-links");
        let stale = link_path(&dir, (7, 1_048_576), Part::File);
        std::fs::create_dir_all(stale.parent().expect("parent")).expect("files dir");
        std::fs::write(&stale, b"old").expect("stale link");
        block_on(open(&Mutex::new(Seen::default()), &dir, 1));
        assert!(!stale.exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn link_names_say_whose_file_they_are() {
        assert_eq!(
            link_owner("-1001234_1048576.bin"),
            Some((-1_001_234, 1_048_576))
        );
        assert_eq!(link_owner("7_2097152_thumb.bin"), Some((7, 2_097_152)));
        assert_eq!(link_owner("notes.txt"), None);
        assert_ne!(
            kept_id((7, 1_048_576), Part::File),
            kept_id((7, 1_048_576), Part::Thumb)
        );
    }

    #[test]
    fn deleted_messages_list_newest_first() {
        let listed = newest_first(vec![
            message("1048576", "a", false),
            message("3145728", "c", false),
            message("2097152", "b", false),
        ]);
        let texts = listed.iter().map(|m| m.text.as_str()).collect::<Vec<_>>();
        assert_eq!(texts, ["c", "b", "a"]);
    }
}
