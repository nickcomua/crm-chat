//! The one notifier for networks on the trait (decision 6, and "Reconciled
//! with the scenarios" 7 in `docs/plans/network-contract.md`).
//!
//! Android's push service (`push.rs`) hands a registered network's push,
//! wake-up, reply and mark-read here. Each goes through the trait
//! (`pushed`, `notices`, `send_message`, `read_from_notice`), and its
//! answer is applied to one `notices::Shown`: what notifications are up.
//! The groups go back to Kotlin, which posts them as before. A test build
//! reads the state through `test_shown_notices` (`mock.rs`).

// Only Android has a push service; the desktop builds it for its tests and
// for `test_shown_notices`.
#![cfg_attr(not(target_os = "android"), allow(dead_code))]

use std::sync::Mutex;
use std::time::Duration;

use crm_chat_core::{NoticeGroup, PushAddress, SendOptions};
use crm_chat_network::notices::{self, Shown};
use crm_chat_network::{Network, Result};
use crm_chat_share::own_chats::Told;
use crm_chat_share::{faces, noticed, shown as rules};

/// Whether ghost mode is on in a chat now.
type Ghost<'a> = &'a (dyn Fn(&str) -> bool + Send + Sync);

/// The longest a woken account gets to catch up before it is asked.
pub(crate) const CATCH_UP: Duration = Duration::from_secs(8);

static SHOWN: Mutex<Shown> = Mutex::new(Shown { groups: Vec::new() });

fn shown_mut<T>(work: impl FnOnce(&mut Shown) -> T) -> T {
    let mut shown = SHOWN
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    work(&mut shown)
}

/// The notifications that are up now.
pub(crate) fn shown() -> Shown {
    shown_mut(|shown| shown.clone())
}

/// The app's data folder, once a push said it.
static DATA: Mutex<Option<std::path::PathBuf>> = Mutex::new(None);

/// What a push told of itself and is not shown until its account says
/// whether that chat notifies, by account.
static HELD: Mutex<Vec<NoticeGroup>> = Mutex::new(Vec::new());

/// Takes what waits for `account`.
fn held(account: &str) -> Vec<NoticeGroup> {
    let mut held = HELD.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let (theirs, others) = std::mem::take(&mut *held)
        .into_iter()
        .partition(|group| group.account == account);
    *held = others;
    theirs
}

/// A file of the app's data folder, where that is known.
fn kept_in(file: &str) -> Option<std::path::PathBuf> {
    let data = DATA.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    data.as_ref().map(|data| data.join(file))
}

/// The app's data folder, for a process with no page.
pub(crate) fn start(data: &std::path::Path) {
    let mut kept = DATA.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    *kept = Some(data.to_owned());
}

/// Notifications with the names the person has for people.
pub(crate) fn named(groups: &mut [NoticeGroup]) {
    if let Some(file) = kept_in(crm_chat_share::people::FILE) {
        crm_chat_share::people::names::tell(&file, groups);
    }
}

/// The notifications answered so far whose photos were not asked for yet
/// ([`photos`]), with their networks.
static FACELESS: Mutex<Vec<(String, Told)>> = Mutex::new(Vec::new());

/// As many as wait there; the last ones stay.
const WAITING: usize = 50;

/// `groups` as the shell gets them: with the photos on this device
/// (`crm_chat_share::faces`). `data` is the app's data folder.
pub(crate) fn faced(
    data: &std::path::Path,
    network: &str,
    groups: &[Told],
) -> Vec<serde_json::Value> {
    let mut waiting = FACELESS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    for one in groups {
        waiting.retain(|(on, known)| {
            (on.as_str(), &known.group.account, known.group.group)
                != (network, &one.group.account, one.group.group)
        });
        if !one.group.notices.is_empty() {
            waiting.push((network.to_owned(), one.clone()));
        }
    }
    let over = waiting.len().saturating_sub(WAITING);
    waiting.drain(..over);
    drop(waiting);
    faces::tell(data, network, groups)
}

/// Asks for the photos the notifications of `network` were shown without, and
/// answers those that have others now, as [`faced`] does.
pub(crate) async fn photos(
    data: &std::path::Path,
    network: &str,
    networks: faces::Networks<'_>,
) -> Vec<serde_json::Value> {
    let told = {
        let mut waiting = FACELESS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let (theirs, others) = std::mem::take(&mut *waiting)
            .into_iter()
            .partition(|(on, _)| on == network);
        *waiting = others;
        let theirs: Vec<(String, Told)> = theirs;
        theirs.into_iter().map(|(_, told)| told).collect()
    };
    let changed = faces::look(data, network, told, networks).await;
    faces::tell(data, network, &changed)
}

/// What was read on this device only: the network counts it as unread still.
fn seen_here() -> noticed::Reads {
    let data = DATA.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let data = data.clone();
    data.map(|data| noticed::seen(&data)).unwrap_or_default()
}

/// A push for `account`: what it shows from the push alone (maybe nothing).
/// Each group replaces its chat's; the others stay. One of a chat that may be
/// among those that do not notify waits for [`woke`], which is next.
pub(crate) async fn pushed(
    network: &dyn Network,
    account: &str,
    payload: &str,
) -> Result<Vec<NoticeGroup>> {
    let mut groups = network
        .pushed(account, payload)
        .await?
        .into_iter()
        .map(|mut group| {
            // The app's key for the chat, whatever the network put there.
            group.group = notices::group_of(&group.chat_id);
            group
        })
        .collect::<Vec<_>>();
    noticed::without_seen(&seen_here(), &mut groups);
    let groups = match kept_in(rules::FILE) {
        Some(file) => {
            let (now, later) = rules::hold(network, &file, groups);
            HELD.lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .extend(later);
            now
        }
        None => groups,
    };
    shown_mut(|shown| shown.apply_pushed(groups.clone()));
    Ok(groups)
}

/// How much older than `since` a message may be and still count as new after
/// a wake: the network's clock and the phone's differ, and a message may come
/// after a newer one.
const LATE: Duration = Duration::from_secs(120);

/// A push woke `account`: opens the network's accounts, waits up to `limit`
/// for it to catch up, and answers what came since `since` (Unix seconds: the
/// app was last on screen, or last notified). A chat left unread before that is
/// no news, however long ago it was; its notification only stays up if it is
/// there. With no such time yet (0) it is what came with the push, by `now`.
pub(crate) async fn woke(
    network: &dyn Network,
    account: &str,
    since: i64,
    now: i64,
    limit: Duration,
) -> Result<notices::UnreadSince> {
    network.push_came(account);
    let since = if since > 0 { since.min(now) } else { now };
    let late = i64::try_from(LATE.as_secs()).unwrap_or(0);
    let told = unread_since(network, account, since - late, Some(limit)).await;
    let waiting = held(account);
    if waiting.is_empty() {
        return told;
    }
    // The account did not come up, so nobody knows whether the chat is one
    // that does not notify: better one too many than one lost.
    let Ok(mut unread) = told else {
        shown_mut(|shown| shown.apply_pushed(waiting.clone()));
        let up = shown().groups.into_iter();
        return Ok(notices::UnreadSince {
            unread: up
                .filter(|group| group.account == account)
                .map(|group| group.group)
                .collect(),
            newest: 0,
            groups: waiting,
        });
    };
    // The list may not have the message yet.
    let read = network.chat_previews(account).await.unwrap_or_default();
    // Somebody among the message requests was never answered.
    let asking = match network.requests() {
        Some(requests) => requests.message_requests(account).await.unwrap_or_default(),
        None => Vec::new(),
    };
    for group in waiting {
        if asking.iter().any(|chat| chat.id == group.chat_id) {
            continue;
        }
        let newest = group.notices.iter().map(|notice| notice.date).max();
        let listed = read
            .iter()
            .any(|chat| chat.id == group.chat_id && Some(chat.date) >= newest);
        if !listed {
            shown_mut(|shown| shown.apply_pushed(vec![group.clone()]));
            unread.unread.push(group.group);
            unread.groups.push(group);
        }
    }
    Ok(unread)
}

/// Telegram's own notifications without what was read on this device only and
/// those of chats that do not notify: an empty one comes down.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(crate) async fn sift(network: &dyn Network, account: &str, groups: &mut [NoticeGroup]) {
    let Some(file) = kept_in(rules::FILE) else {
        return;
    };
    noticed::without_seen(&seen_here(), groups);
    let private = |group: &NoticeGroup| !group.is_group && !group.notices.is_empty();
    if !groups.iter().any(private) {
        return;
    }
    let mut chats = network.chat_previews(account).await.unwrap_or_default();
    chats.retain(|chat| {
        chat.unread > 0
            && groups
                .iter()
                .any(|group| private(group) && group.chat_id == chat.id)
    });
    rules::count(network, &file, account, 0, &mut chats).await;
    for group in groups {
        if chats
            .iter()
            .any(|chat| chat.id == group.chat_id && chat.unread == 0)
        {
            group.notices.clear();
        }
    }
}

/// How far each network's `news` was heard, by the network's name.
pub(crate) type Heard = std::collections::BTreeMap<String, u64>;

/// Waits up to `wait` for something to happen in an account of any of
/// `networks` since `seen`, an earlier answer, and answers what to pass next.
/// An empty `seen` answers at once: how far each is now. A network without
/// `news` is left out.
pub(crate) async fn heard<'a>(
    networks: impl IntoIterator<Item = &'a std::sync::Arc<dyn Network>>,
    seen: &Heard,
    wait: Duration,
) -> Heard {
    let networks: Vec<_> = networks
        .into_iter()
        .filter(|network| network.has_news())
        .map(|network| (network.network().as_str().to_owned(), network))
        .collect();
    let mut now = Heard::new();
    for (name, network) in &networks {
        if let Some(count) = network.news(0, Duration::ZERO).await {
            now.insert(name.clone(), count);
        }
    }
    if now.is_empty() {
        tokio::time::sleep(wait).await;
    }
    if now != *seen || now.is_empty() {
        return now;
    }
    let asked = networks.iter().filter(|(name, _)| seen.contains_key(name));
    let waits = asked.map(|(name, network)| {
        let last = seen.get(name).copied().unwrap_or(0);
        Box::pin(async move { (name, network.news(last, wait).await) })
    });
    let ((name, count), _, _) = futures_util::future::select_all(waits).await;
    if let Some(count) = count {
        now.insert(name.clone(), count);
    }
    now
}

/// What an app that stays connected shows of `account` by itself
/// ([`notices::unread_since`]). `catch_up` opens the accounts first and waits
/// up to that long.
pub(crate) async fn unread_since(
    network: &dyn Network,
    account: &str,
    since: i64,
    catch_up: Option<Duration>,
) -> Result<notices::UnreadSince> {
    if let Some(limit) = catch_up {
        network.restore().await?;
        notices::caught_up(
            limit,
            network.catch_up_grace(),
            || network.connection(account),
            tokio::time::sleep,
        )
        .await;
    }
    let mut chats = network.chat_previews(account).await?;
    let seen = seen_here();
    noticed::count_seen(&seen, &mut chats);
    if let Some(file) = kept_in(rules::FILE) {
        rules::count(network, &file, account, since, &mut chats).await;
    }
    let mut unread = notices::unread_among(network, account, since, &chats).await?;
    noticed::without_seen(&seen, &mut unread.groups);
    shown_mut(|shown| shown.apply_notices(account, unread.groups.clone()));
    Ok(unread)
}

/// Reply from a chat's notification; its notification comes down. In a chat
/// in `ghost` mode the text goes and nobody is told that it was read; the
/// answer is then as [`read`]'s.
pub(crate) async fn replied(
    network: &dyn Network,
    account: &str,
    chat_id: &str,
    text: &str,
    ghost: Ghost<'_>,
) -> Result<Option<i64>> {
    network.restore().await?;
    network
        .send_message(account, chat_id, text, None, &SendOptions::default())
        .await?;
    // Asked only now: sending may have waited for a connection.
    let here = if ghost(chat_id) {
        read_quietly(network, account, chat_id).await?
    } else {
        network.read_from_notice(account, chat_id).await?;
        None
    };
    shown_mut(|shown| shown.dismiss(account, chat_id));
    Ok(here)
}

/// Reads a chat for this account alone. Where the network's client cannot keep
/// that, the answer is up to when it is read on this device
/// (`crm_chat_share::noticed`): what its notification showed.
async fn read_quietly(network: &dyn Network, account: &str, chat_id: &str) -> Result<Option<i64>> {
    if let Some(quiet) = network.private_reading() {
        network.restore().await?;
        quiet.read_privately(account, chat_id, &[]).await?;
        return Ok(None);
    }
    let up = shown().for_chat(chat_id).and_then(|group| {
        let dates = group.notices.iter().map(|notice| i64::from(notice.date));
        dates.max()
    });
    if up.is_some() {
        return Ok(up);
    }
    // It was put up before this process: all the chat's list has is read.
    network.restore().await?;
    let chats = network.chat_previews(account).await?;
    let chat = chats.iter().find(|chat| chat.id == chat_id);
    Ok(chat.map(|chat| i64::from(chat.date)))
}

/// Mark read from a chat's notification; its notification comes down. In
/// `ghost` mode it is read for this account alone; the answer is up to when,
/// where only the page can keep that (`crm_chat_share::noticed`).
pub(crate) async fn read(
    network: &dyn Network,
    account: &str,
    chat_id: &str,
    ghost: Ghost<'_>,
) -> Result<Option<i64>> {
    if !ghost(chat_id) {
        network.restore().await?;
        // Opening the accounts may have taken a while.
        if !ghost(chat_id) {
            network.read_from_notice(account, chat_id).await?;
        }
    }
    let here = if ghost(chat_id) {
        read_quietly(network, account, chat_id).await?
    } else {
        None
    };
    shown_mut(|shown| shown.dismiss(account, chat_id));
    Ok(here)
}

/// Keeps for the page what [`read`] or [`replied`] read on this device only.
/// `data` is the app's data folder.
pub(crate) fn keep(data: &std::path::Path, chat_id: &str, here: Option<i64>) -> Result<()> {
    let Some(at) = here else { return Ok(()) };
    noticed::add(&data.join(noticed::FILE), chat_id, at)
}

/// Where `account`'s pushes go now; `None` forgets it.
pub(crate) async fn address(
    network: &dyn Network,
    account: &str,
    address: Option<PushAddress>,
) -> Result<()> {
    network.set_push_address(account, address).await
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use crm_chat_network::testing::Bare;
    use crm_chat_network::Network;

    use crm_chat_share::ghost::Rules;

    use super::{heard, read, replied, shown, unread_since, woke, Heard};

    #[test]
    fn a_chat_with_nothing_new_since_the_app_was_open_is_not_shown_but_stays_up() {
        let network = Bare::default();
        network.receive("since-a:1", "hello");
        tauri::async_runtime::block_on(async {
            let limit = Some(Duration::from_secs(1));
            let all = unread_since(&network, "since-a", 0, limit)
                .await
                .expect("unread");
            assert_eq!(all.groups.len(), 1);
            assert_eq!(all.unread, [all.groups[0].group]);
            // The same second still counts: another message may share it.
            let same = unread_since(&network, "since-a", all.newest, None)
                .await
                .expect("unread");
            assert_eq!(same.groups.len(), 1);
            let later = unread_since(&network, "since-a", all.newest + 1, None)
                .await
                .expect("unread");
            assert!(later.groups.is_empty());
            assert_eq!(later.newest, 0);
            assert_eq!(later.unread, all.unread);
        });
    }

    #[test]
    fn any_network_wakes_the_one_who_listens_to_all() {
        let telling = Arc::new(Bare::told());
        let quiet: Arc<dyn Network> = Arc::new(Bare::default());
        let other: Arc<dyn Network> = Arc::new(crm_chat_discord::page::Accounts::new(
            std::env::temp_dir().join("crm-chat-heard"),
        ));
        let networks: Vec<Arc<dyn Network>> = vec![quiet, telling.clone(), other];
        tauri::async_runtime::block_on(async {
            let long = Duration::from_secs(30);
            let first = heard(&networks, &Heard::new(), long).await;
            assert_eq!(first.keys().collect::<Vec<_>>(), ["discord", "whatsapp"]);
            let (next, ()) = futures_util::future::join(heard(&networks, &first, long), async {
                tokio::time::sleep(Duration::from_millis(20)).await;
                telling.receive("heard-a:1", "hello");
            })
            .await;
            assert_eq!(next["whatsapp"], first["whatsapp"] + 1);
            assert_eq!(next["discord"], first["discord"]);
            // What came while nobody listened is heard at once.
            telling.receive("heard-a:1", "again");
            let last = heard(&networks, &next, long).await;
            assert_eq!(last["whatsapp"], next["whatsapp"] + 1);
        });
    }

    /// Later than any message of these tests.
    const NOW: i64 = 4_000_000_000;

    #[test]
    fn a_wake_shows_no_chat_that_was_unread_long_before() {
        let network = Bare::default();
        network.receive("old-a:1", "from years ago");
        tauri::async_runtime::block_on(async {
            let limit = Duration::from_secs(1);
            let sent = unread_since(&network, "old-a", 0, None)
                .await
                .expect("unread")
                .newest;
            for (since, now, shows, why) in [
                (sent + 1000, sent + 2000, 0, "the app was open since"),
                (0, sent + 2000, 0, "the first push, the message is older"),
                (0, sent + 1, 1, "the first push, the message came with it"),
                (sent - 1, sent + 2000, 1, "it came after the app was left"),
                (sent + 60, sent + 2000, 1, "the clocks differ a little"),
                (sent + 9000, sent + 1, 1, "the kept time is in the future"),
            ] {
                let woken = woke(&network, "old-a", since, now, limit)
                    .await
                    .expect("woke");
                assert_eq!(woken.groups.len(), shows, "{why}");
                assert_eq!(woken.unread.len(), 1, "it stays up if it is: {why}");
            }
        });
    }

    #[test]
    fn what_the_page_read_here_is_not_notified_of() {
        let folder = std::env::temp_dir().join(format!("crm-notifier-seen-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a folder");
        // The page's word on it (`seen_here`): the network counts both unread.
        std::fs::write(folder.join(".seen-here.json"), r#"{"seen-a:1":10}"#).expect("written");
        super::start(&folder);
        let network = Bare::default();
        network.receive("seen-a:1", "read here");
        network.receive("seen-a:2", "not read");
        let shows = |unread: &crm_chat_network::notices::UnreadSince| {
            let groups = unread.groups.iter();
            let texts = groups.flat_map(|group| group.notices.iter().map(|one| one.text.clone()));
            (texts.collect::<Vec<_>>(), unread.unread.len())
        };
        tauri::async_runtime::block_on(async {
            let limit = Some(Duration::from_secs(1));
            let all = unread_since(&network, "seen-a", 0, limit).await;
            // Nor does one that is up stay.
            assert_eq!(shows(&all.expect("unread")), (vec!["not read".into()], 1));
            network.receive("seen-a:1", "since then");
            let all = unread_since(&network, "seen-a", 0, None)
                .await
                .expect("unread");
            assert_eq!(shows(&all).1, 2);
            assert!(shows(&all).0.contains(&"since then".to_owned()));
            assert!(!shows(&all).0.contains(&"read here".to_owned()));

            // Telegram's own, which it puts up again as the app starts.
            let mut own = all.groups.clone();
            for group in &mut own {
                for notice in &mut group.notices {
                    notice.date = 10;
                }
            }
            super::sift(&network, "seen-a", &mut own).await;
            for group in own {
                let read = group.chat_id == "seen-a:1";
                assert_eq!(group.notices.is_empty(), read, "{}", group.chat_id);
            }
        });
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_wake_shows_the_unread_chats_and_reading_takes_one_down() {
        let network = Bare::default();
        network.receive("notifier-a:1", "hello");
        network.receive("notifier-a:2", "there");
        tauri::async_runtime::block_on(async {
            let groups = woke(&network, "notifier-a", 1, NOW, Duration::from_secs(1))
                .await
                .expect("woke")
                .groups;
            assert_eq!(groups.len(), 2);
            let up = shown();
            assert_eq!(
                up.for_chat("notifier-a:1")
                    .map(|group| group.notices[0].text.clone()),
                Some("hello".into())
            );
            read(&network, "notifier-a", "notifier-a:1", &|_| false)
                .await
                .expect("read");
            let up = shown();
            assert!(up.for_chat("notifier-a:1").is_none());
            assert!(up.for_chat("notifier-a:2").is_some());
            assert_eq!(network.unread("notifier-a:1"), 0);
            // A later wake is the account's whole truth again.
            let groups = woke(&network, "notifier-a", 1, NOW, Duration::from_secs(1))
                .await
                .expect("woke")
                .groups;
            assert_eq!(groups.len(), 1);
            assert!(shown().for_chat("notifier-a:2").is_some());
        });
    }

    #[test]
    fn a_notification_in_ghost_mode_marks_nothing_read() {
        let network = Bare::default();
        let ghost = Rules {
            on: vec!["notifier-g:1".into()],
            ..Rules::default()
        };
        network.receive("notifier-g:1", "hello");
        network.receive("notifier-g:2", "there");
        tauri::async_runtime::block_on(async {
            for chat in ["notifier-g:1", "notifier-g:2"] {
                woke(&network, "notifier-g", 1, NOW, Duration::from_secs(1))
                    .await
                    .expect("woke");
                let sent = shown().for_chat(chat).map(|up| up.notices[0].date);
                let here = replied(&network, "notifier-g", chat, "yes", &|chat| {
                    ghost.hold(chat)
                })
                .await
                .expect("replied");
                // Read here, up to what its notification showed.
                let quiet = sent.filter(|_| ghost.hold(chat)).map(i64::from);
                assert_eq!(here, quiet, "{chat}");
                assert!(shown().for_chat(chat).is_none(), "{chat} comes down");
            }
            assert_eq!(network.unread("notifier-g:1"), 1);
            assert_eq!(network.unread("notifier-g:2"), 0);
            // Its notification was put up by an earlier process.
            let here = read(&network, "notifier-g", "notifier-g:1", &|chat| {
                ghost.hold(chat)
            })
            .await
            .expect("read");
            assert!(here.is_some_and(|at| at > 0), "{here:?}");
            assert_eq!(network.unread("notifier-g:1"), 1);

            // Turned on while the accounts were being opened.
            network.receive("notifier-g:2", "again");
            let asked = std::sync::atomic::AtomicBool::new(false);
            let later = |_: &str| asked.swap(true, std::sync::atomic::Ordering::SeqCst);
            read(&network, "notifier-g", "notifier-g:2", &later)
                .await
                .expect("read");
            assert_eq!(network.unread("notifier-g:2"), 1);
        });
    }
}
