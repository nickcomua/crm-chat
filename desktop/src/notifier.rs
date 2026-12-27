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

/// A push for `account`: what it shows from the push alone (maybe nothing).
/// Each group replaces its chat's; the others stay.
pub(crate) async fn pushed(
    network: &dyn Network,
    account: &str,
    payload: &str,
) -> Result<Vec<NoticeGroup>> {
    let groups = network
        .pushed(account, payload)
        .await?
        .into_iter()
        .map(|mut group| {
            // The app's key for the chat, whatever the network put there.
            group.group = notices::group_of(&group.chat_id);
            group
        })
        .collect::<Vec<_>>();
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
    let since = if since > 0 { since.min(now) } else { now };
    let late = i64::try_from(LATE.as_secs()).unwrap_or(0);
    unread_since(network, account, since - late, Some(limit)).await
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
    let unread = notices::unread_since(network, account, since).await?;
    shown_mut(|shown| shown.apply_notices(account, unread.groups.clone()));
    Ok(unread)
}

/// Reply from a chat's notification; its notification comes down. In a chat
/// in `ghost` mode the text goes and nothing is marked read.
pub(crate) async fn replied(
    network: &dyn Network,
    account: &str,
    chat_id: &str,
    text: &str,
    ghost: Ghost<'_>,
) -> Result<()> {
    network.restore().await?;
    network
        .send_message(account, chat_id, text, None, &SendOptions::default())
        .await?;
    // Asked only now: sending may have waited for a connection.
    if !ghost(chat_id) {
        network.read_from_notice(account, chat_id).await?;
    }
    shown_mut(|shown| shown.dismiss(account, chat_id));
    Ok(())
}

/// Mark read from a chat's notification; its notification comes down, and in
/// `ghost` mode that is all.
pub(crate) async fn read(
    network: &dyn Network,
    account: &str,
    chat_id: &str,
    ghost: Ghost<'_>,
) -> Result<()> {
    if !ghost(chat_id) {
        network.restore().await?;
        // Opening the accounts may have taken a while.
        if !ghost(chat_id) {
            network.read_from_notice(account, chat_id).await?;
        }
    }
    shown_mut(|shown| shown.dismiss(account, chat_id));
    Ok(())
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
    use std::time::Duration;

    use crm_chat_network::testing::Bare;

    use crm_chat_share::ghost::Rules;

    use super::{read, replied, shown, unread_since, woke};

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
                replied(&network, "notifier-g", chat, "yes", &|chat| {
                    ghost.hold(chat)
                })
                .await
                .expect("replied");
                assert!(shown().for_chat(chat).is_none(), "{chat} comes down");
            }
            assert_eq!(network.unread("notifier-g:1"), 1);
            assert_eq!(network.unread("notifier-g:2"), 0);
            read(&network, "notifier-g", "notifier-g:1", &|chat| {
                ghost.hold(chat)
            })
            .await
            .expect("read");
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
