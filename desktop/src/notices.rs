//! Notifications for the networks without TDLib's notification groups
//! (WhatsApp, Messenger, Instagram): Android's push handling wakes an
//! account (`push.rs`), the account catches up, and the chats with unread
//! messages become notifications, one per chat. Muted chats are left out.
//! The answer is complete: a chat with no notice here has none to show, so
//! the app takes down that account's others.
#![cfg_attr(not(target_os = "android"), allow(dead_code))]

use std::future::Future;
use std::time::{Duration, Instant};

use crm_chat_core::{ChatKind, ChatPreview, Connection, Message, Notice, NoticeGroup};

/// At most this many of a chat's newest unread messages are shown.
const SHOWN: usize = 5;

/// The app's key for a chat's notification: the same number for the same
/// chat id every time, so a later wake-up replaces it (FNV-1a, positive).
pub(crate) fn group_of(chat_id: &str) -> i32 {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in chat_id.bytes() {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    (hash & 0x7fff_ffff) as i32
}

/// The chats that should show a notification: unread, not muted, not one's
/// own notes.
pub(crate) fn unread(previews: &[ChatPreview]) -> Vec<&ChatPreview> {
    previews
        .iter()
        .filter(|chat| chat.unread > 0 && !chat.muted && chat.kind != ChatKind::Saved)
        .collect()
}

/// A chat's notification: its newest unread messages from others, or the
/// preview's line when they could not be read.
pub(crate) fn group(account: &str, chat: &ChatPreview, messages: &[Message]) -> NoticeGroup {
    let count = usize::try_from(chat.unread).unwrap_or(0).min(SHOWN);
    let mut notices = messages
        .iter()
        .rev()
        .filter(|message| !message.outgoing && !message.deleted)
        .take(count)
        .map(|message| Notice {
            id: message.date,
            date: message.date,
            sender: message
                .sender
                .as_ref()
                .map(|sender| sender.name.clone())
                .unwrap_or_default(),
            text: text_of(message),
            silent: false,
        })
        .collect::<Vec<_>>();
    notices.reverse();
    if notices.is_empty() {
        notices.push(Notice {
            id: chat.date,
            date: chat.date,
            sender: String::new(),
            text: if chat.text.trim().is_empty() {
                "New message".into()
            } else {
                chat.text.clone()
            },
            silent: false,
        });
    }
    NoticeGroup {
        account: account.to_owned(),
        group: group_of(&chat.id),
        chat_id: chat.id.clone(),
        title: chat.title.clone(),
        is_group: !matches!(chat.kind, ChatKind::Dialog),
        notices,
    }
}

/// A message's line: its text, or what it holds.
fn text_of(message: &Message) -> String {
    if !message.text.trim().is_empty() {
        return message.text.clone();
    }
    if message.media.is_some() {
        "Media".into()
    } else {
        "New message".into()
    }
}

/// How often a woken account's connection is looked at.
const LOOK_EVERY: Duration = Duration::from_millis(250);

/// Waits for a woken account to catch up: until its connection is `Ready`
/// and then `grace` more (for what comes right after the connect), or until
/// it cannot be (logged out, refused), or `limit` at most. `state` reads the
/// connection; an account it cannot read is waited for as if connecting.
pub(crate) async fn caught_up<F, Fut>(limit: Duration, grace: Duration, mut state: F)
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<Connection, String>>,
{
    let end = Instant::now() + limit;
    loop {
        match state().await {
            Ok(Connection::Ready) => {
                let left = end.saturating_duration_since(Instant::now());
                tokio::time::sleep(grace.min(left)).await;
                return;
            }
            Ok(
                Connection::LoggedOut
                | Connection::Replaced
                | Connection::Banned
                | Connection::Outdated
                | Connection::Refused
                | Connection::ActionRequired,
            ) => return,
            _ => {}
        }
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return;
        }
        tokio::time::sleep(LOOK_EVERY.min(left)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::{caught_up, group, group_of, unread};
    use crm_chat_core::{ChatKind, ChatPreview, Connection, Message, Receipt, Sender};
    use std::cell::Cell;
    use std::time::{Duration, Instant};

    fn preview(id: &str, unread: i32, muted: bool) -> ChatPreview {
        ChatPreview {
            id: id.into(),
            text: "last line".into(),
            by: None,
            date: 100,
            unread,
            mentions: 0,
            carriage: None,
            closed: None,
            sim: None,
            receipt: Receipt::None,
            draft: String::new(),
            photo: None,
            mini: None,
            title: "Ann".into(),
            kind: ChatKind::Dialog,
            pinned: false,
            archived: false,
            order: "0".into(),
            muted,
            folders: Vec::new(),
            marked_unread: false,
            read_outbox: String::new(),
            auto_delete: 0,
            can_delete_for_all: false,
            forum: false,
            thread: None,
            scheduled: false,
            read_inbox: String::new(),
            reactions: 0,
            badge: None,
        }
    }

    fn message(id: &str, date: i32, outgoing: bool, text: &str) -> Message {
        Message {
            id: id.into(),
            text: text.into(),
            outgoing,
            date,
            sender: Some(Sender {
                id: "u1".into(),
                name: "Ann".into(),
            }),
            ..Message::default()
        }
    }

    #[test]
    fn a_chat_keeps_its_key() {
        assert_eq!(group_of("a:1"), group_of("a:1"));
        assert_ne!(group_of("a:1"), group_of("a:2"));
        assert!(group_of("whatever") >= 0);
    }

    #[test]
    fn muted_and_read_chats_have_no_notification() {
        let chats = [
            preview("a:1", 2, false),
            preview("a:2", 0, false),
            preview("a:3", 4, true),
        ];
        let shown = unread(&chats);
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].id, "a:1");
    }

    #[test]
    fn the_newest_unread_messages_from_others_are_shown_oldest_first() {
        let chat = preview("a:1", 2, false);
        let messages = [
            message("1", 10, false, "old"),
            message("2", 20, false, "first"),
            message("3", 25, true, "mine"),
            message("4", 30, false, "second"),
        ];
        let group = group("a", &chat, &messages);
        assert_eq!(group.chat_id, "a:1");
        assert!(!group.is_group);
        let texts = group
            .notices
            .iter()
            .map(|n| n.text.as_str())
            .collect::<Vec<_>>();
        assert_eq!(texts, ["first", "second"]);
        assert_eq!(group.notices[0].sender, "Ann");
    }

    #[test]
    fn without_messages_the_preview_line_is_shown() {
        let chat = preview("a:1", 3, false);
        let group = group("a", &chat, &[]);
        assert_eq!(group.notices.len(), 1);
        assert_eq!(group.notices[0].text, "last line");
        assert_eq!(group.title, "Ann");
        assert_eq!(chat.kind, ChatKind::Dialog);
    }

    /// Runs the wait with the connection going through `states`, one per
    /// look (the last one stays), and says how long it took.
    fn wait(states: &[Connection], limit: u64, grace: u64) -> (Duration, usize) {
        let looks = Cell::new(0);
        let started = Instant::now();
        tauri::async_runtime::block_on(caught_up(
            Duration::from_millis(limit),
            Duration::from_millis(grace),
            || {
                let at = looks.get();
                looks.set(at + 1);
                let state = states[at.min(states.len() - 1)];
                async move { Ok::<_, String>(state) }
            },
        ));
        (started.elapsed(), looks.get())
    }

    #[test]
    fn a_ready_account_is_asked_after_the_grace() {
        let (took, looks) = wait(&[Connection::Ready], 5_000, 100);
        assert_eq!(looks, 1);
        assert!(
            took >= Duration::from_millis(100) && took < Duration::from_secs(2),
            "{took:?}"
        );
    }

    #[test]
    fn a_connecting_account_is_waited_for() {
        let states = [
            Connection::Connecting,
            Connection::Updating,
            Connection::Ready,
        ];
        let (took, looks) = wait(&states, 5_000, 0);
        assert_eq!(looks, 3);
        assert!(
            took >= Duration::from_millis(500) && took < Duration::from_secs(2),
            "{took:?}"
        );
    }

    #[test]
    fn a_logged_out_account_is_not_waited_for() {
        let (took, looks) = wait(&[Connection::LoggedOut], 5_000, 1_000);
        assert_eq!(looks, 1);
        assert!(took < Duration::from_millis(500), "{took:?}");
    }

    #[test]
    fn the_wait_ends_at_the_limit() {
        let (took, _) = wait(&[Connection::WaitingForNetwork], 600, 1_000);
        assert!(
            took >= Duration::from_millis(600) && took < Duration::from_secs(2),
            "{took:?}"
        );
    }
}
