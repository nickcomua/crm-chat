//! Chats read from their notification in ghost mode, on a network that would
//! tell the sender: they are read on this device only, and what was read here
//! the page keeps (`web/src/readHere.ts`). It may not run then, so until it
//! asks (`read_here`) the chats wait in a file.
//!
//! And the other way: what the page has read on this device only, it tells
//! (`seen_here`). The network counts those messages as unread still, and a
//! notification of them would be of something read ([`seen`]).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use crm_chat_core::{ChatPreview, NoticeGroup};
use crm_chat_network::{Error, Result};
use serde::Deserialize;

use crate::{aside, Hub};

/// The file's name, in the app's data folder.
pub const FILE: &str = ".read-here.json";

/// The file of what the page has read here, beside it.
const SEEN: &str = ".seen-here.json";

/// Chats by id, each read up to a time (Unix seconds).
pub type Reads = BTreeMap<String, i64>;

/// `read_here`: what the page has of an earlier answer, and keeps itself now.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Taken {
    #[serde(default)]
    pub taken: Reads,
}

/// One change at a time: each reads the file and writes it whole.
fn turn() -> MutexGuard<'static, ()> {
    static TURN: Mutex<()> = Mutex::new(());
    TURN.lock().unwrap_or_else(PoisonError::into_inner)
}

fn failed(error: std::io::Error) -> Error {
    Error::new(format!("what was read here was not kept: {error}"))
}

/// What waits; nothing in a file that cannot be read as ours.
fn waiting(path: &Path) -> Result<Reads> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes).unwrap_or_default()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Reads::new()),
        Err(error) => Err(failed(error)),
    }
}

/// `seen_here`: all that the page has read on this device only, the start of
/// the page that tells it, and which of its changes this is.
#[derive(Debug, Clone, Deserialize)]
pub struct Seen {
    pub reads: Reads,
    page: String,
    nth: u64,
}

pub(crate) async fn tell(hub: &dyn Hub, told: Seen) -> Result<()> {
    // Two on their way may overtake each other.
    static LAST: Mutex<BTreeMap<PathBuf, (String, u64)>> = Mutex::new(BTreeMap::new());
    let path = hub.read_here()?.with_file_name(SEEN);
    aside(move || {
        let _turn = turn();
        let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
        let known = last.get(&path);
        if known.is_some_and(|(page, nth)| *page == told.page && *nth > told.nth) {
            return Ok(());
        }
        keep(&path, &told.reads)?;
        last.insert(path, (told.page, told.nth));
        Ok(())
    })
    .await
}

/// What was read on this device only, in the page or from a notification that
/// the page has not heard of yet. `data` is the app's data folder.
pub fn seen(data: &Path) -> Reads {
    let _turn = turn();
    let mut reads = waiting(&data.join(SEEN)).unwrap_or_default();
    for (chat, at) in waiting(&data.join(FILE)).unwrap_or_default() {
        let upto = reads.entry(chat).or_insert(at);
        *upto = at.max(*upto);
    }
    reads
}

/// Takes the messages read here out of notifications; one that has nothing
/// left comes down.
pub fn without_seen(reads: &Reads, groups: &mut [NoticeGroup]) {
    for group in groups {
        let chat = reads.get(&group.chat_id);
        let chat_id = &group.chat_id;
        group.notices.retain(|notice| {
            // Of a forum one topic may be read further than all of it.
            let topic = notice.thread.as_ref();
            let topic = topic.and_then(|topic| reads.get(&format!("{chat_id}~{topic}")));
            // One without a time may be a new one.
            notice.date == 0
                || chat
                    .max(topic)
                    .is_none_or(|upto| i64::from(notice.date) > *upto)
        });
    }
}

/// The chats whose newest message was read here have nothing to notify of.
pub fn count_seen(reads: &Reads, chats: &mut [ChatPreview]) {
    for chat in chats {
        if chat.date > 0
            && reads
                .get(&chat.id)
                .is_some_and(|upto| i64::from(chat.date) <= *upto)
        {
            chat.unread = 0;
        }
    }
}

fn keep(path: &Path, reads: &Reads) -> Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(failed)?;
    }
    crm_chat_network::whole::write_newest(path, || serde_json::to_vec(reads).ok()).map_err(failed)
}

/// A chat was read here, up to `at`.
pub fn add(path: &Path, chat_id: &str, at: i64) -> Result<()> {
    let _turn = turn();
    let mut reads = waiting(path)?;
    let upto = reads.entry(chat_id.to_owned()).or_insert(at);
    *upto = at.max(*upto);
    keep(path, &reads)
}

/// Forgets what the page took, and answers what waits still.
pub fn take(path: &Path, taken: &Reads) -> Result<Reads> {
    let _turn = turn();
    let mut reads = waiting(path)?;
    let before = reads.len();
    // One read further since is news to the page.
    reads.retain(|chat, at| taken.get(chat).is_none_or(|taken| *at > *taken));
    if reads.len() != before {
        keep(path, &reads)?;
    }
    Ok(reads)
}

pub(crate) async fn run(hub: &dyn Hub, asked: Taken) -> Result<Reads> {
    let path: PathBuf = hub.read_here()?;
    aside(move || take(&path, &asked.taken)).await
}

#[cfg(test)]
mod tests {
    use crm_chat_core::{Notice, NoticeGroup};

    use super::{add, keep, seen, take, without_seen, Reads, FILE, SEEN};

    #[test]
    fn what_was_read_here_is_in_no_notification() {
        let folder = std::env::temp_dir().join(format!("crm-chat-seen-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        assert_eq!(seen(&folder), Reads::new());
        let page = Reads::from([("a:1".into(), 20), ("a:2".into(), 20)]);
        keep(&folder.join(SEEN), &page).expect("told");
        // Read further from a notification, while no page runs.
        add(&folder.join(FILE), "a:2", 30).expect("kept");
        let reads = seen(&folder);
        assert_eq!(reads, Reads::from([("a:1".into(), 20), ("a:2".into(), 30)]));
        let group = |chat: &str, dates: &[i32]| NoticeGroup {
            account: "a".into(),
            group: 1,
            chat_id: chat.into(),
            title: "T".into(),
            is_group: false,
            one: None,
            notices: dates
                .iter()
                .map(|date| Notice {
                    id: *date,
                    date: *date,
                    sender: String::new(),
                    sender_id: String::new(),
                    thread: None,
                    text: String::new(),
                    label: false,
                    silent: false,
                })
                .collect(),
        };
        let mut groups = [
            group("a:1", &[10, 20]),
            group("a:2", &[20, 31]),
            group("a:3", &[10]),
        ];
        without_seen(&reads, &mut groups);
        let left: Vec<Vec<i32>> = groups
            .iter()
            .map(|group| group.notices.iter().map(|notice| notice.date).collect())
            .collect();
        assert_eq!(left, [vec![], vec![31], vec![10]]);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_topic_read_here_is_in_no_notification() {
        let notice = |topic: &str, date| Notice {
            id: date,
            date,
            sender: String::new(),
            sender_id: String::new(),
            thread: Some(topic.into()),
            text: String::new(),
            label: false,
            silent: false,
        };
        let mut groups = [NoticeGroup {
            account: "a".into(),
            group: 1,
            chat_id: "a:-1".into(),
            title: "Forum".into(),
            is_group: true,
            one: None,
            notices: vec![
                notice("t1", 5),
                notice("t1", 10),
                notice("t2", 10),
                notice("t2", 21),
            ],
        }];
        // The forum was once read whole up to 7, and one topic since.
        let reads = Reads::from([("a:-1".into(), 7), ("a:-1~t2".into(), 20)]);
        without_seen(&reads, &mut groups);
        let left = groups[0].notices.iter();
        let left: Vec<_> = left
            .map(|kept| (kept.thread.as_deref(), kept.date))
            .collect();
        assert_eq!(left, [(Some("t1"), 10), (Some("t2"), 21)]);
    }

    #[test]
    fn a_chat_waits_until_the_page_took_it() {
        let folder = std::env::temp_dir().join(format!("crm-chat-noticed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let path = folder.join(FILE);
        let none = Reads::new();
        assert_eq!(take(&path, &none).expect("no file"), none);
        add(&path, "a:1", 10).expect("kept");
        add(&path, "a:2", 20).expect("kept");
        // An older notification takes nothing back.
        add(&path, "a:1", 5).expect("kept");
        let first = take(&path, &none).expect("waiting");
        assert_eq!(first, Reads::from([("a:1".into(), 10), ("a:2".into(), 20)]));
        // Asked again before the page had it: still there.
        assert_eq!(take(&path, &none).expect("waiting"), first);
        add(&path, "a:2", 30).expect("kept");
        let since = Reads::from([("a:2".into(), 30)]);
        assert_eq!(take(&path, &first).expect("waiting"), since);
        assert_eq!(take(&path, &since).expect("waiting"), none);
        let _ = std::fs::remove_dir_all(&folder);
    }
}
