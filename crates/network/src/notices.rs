//! Notifications made from the chat list (decision 6): the default of
//! [`Network::notices`], for networks without
//! notification groups of their own (WhatsApp, Messenger, Instagram).
//! Moved from `desktop/src/notices.rs`, which the shell keeps until its
//! dispatcher goes through the trait.
//!
//! The chats with unread messages become notifications, one per chat; muted
//! chats and Saved Messages are left out. The answer is complete: a chat
//! with no notice here has none to show, so the app takes down that
//! account's others.

use std::future::Future;
use std::time::{Duration, Instant};

use crm_chat_core::{ChatKind, ChatPreview, Connection, Message, Notice, NoticeGroup};

use crate::{Network, Result};

/// At most this many of a chat's newest unread messages are shown.
pub const SHOWN: usize = 5;

/// The app's key for a chat's notification: the same number for the same
/// chat id every time, so a later wake-up replaces it (FNV-1a, positive).
/// [`Network::pushed`] groups use it too.
pub fn group_of(chat_id: &str) -> i32 {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in chat_id.bytes() {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    (hash & 0x7fff_ffff) as i32
}

/// The chats that should show a notification: unread, not muted, not one's
/// own notes.
pub fn unread(previews: &[ChatPreview]) -> Vec<&ChatPreview> {
    previews
        .iter()
        .filter(|chat| chat.unread > 0 && !chat.muted && chat.kind != ChatKind::Saved)
        .collect()
}

/// A chat's notification: its newest unread messages from others (oldest
/// first), or the preview's line when they could not be read. `messages`
/// is a history page, oldest first.
pub fn group(account: &str, chat: &ChatPreview, messages: &[Message]) -> NoticeGroup {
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
            sender_id: message
                .sender
                .as_ref()
                .map(|sender| sender.id.clone())
                .unwrap_or_default(),
            thread: message.thread.clone(),
            text: text_of(message),
            label: message.label || message.text.trim().is_empty(),
            silent: false,
        })
        .collect::<Vec<_>>();
    notices.reverse();
    if notices.is_empty() {
        notices.push(Notice {
            id: chat.date,
            date: chat.date,
            sender: String::new(),
            sender_id: String::new(),
            thread: chat.thread.clone(),
            text: if chat.text.trim().is_empty() {
                "New message".into()
            } else {
                chat.text.clone()
            },
            label: chat.label || chat.text.trim().is_empty(),
            silent: false,
        });
    }
    NoticeGroup {
        account: account.to_owned(),
        group: group_of(&chat.id),
        chat_id: chat.id.clone(),
        title: chat.title.clone(),
        is_group: !matches!(chat.kind, ChatKind::Dialog),
        one: chat.one.clone(),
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

/// The ids of the newest messages from others, which marking a chat read
/// from its notification takes. `messages` is a history page, oldest
/// first.
pub fn incoming(messages: &[Message]) -> Vec<String> {
    messages
        .iter()
        .rev()
        .filter(|message| !message.outgoing)
        .take(20)
        .map(|message| message.id.clone())
        .collect()
}

/// The default [`Network::notices`]: every unread,
/// unmuted chat with its newest unread messages. A chat whose history
/// cannot be read shows its preview line.
pub async fn from_chats<N: Network + ?Sized>(network: &N, id: &str) -> Result<Vec<NoticeGroup>> {
    let previews = network.chat_previews(id).await?;
    let mut groups = Vec::new();
    for chat in unread(&previews) {
        if !network.notifies_of(id, &chat.id).await {
            continue;
        }
        let messages = network
            .messages(id, &chat.id, None)
            .await
            .unwrap_or_default();
        groups.push(group(id, chat, &messages));
    }
    Ok(groups)
}

/// What an app that stays connected ([`Network::news`]) shows of an account.
#[derive(Debug, Clone, serde::Serialize)]
pub struct UnreadSince {
    /// The unread chats with a message at the asked time or later.
    pub groups: Vec<NoticeGroup>,
    /// The newest of those messages' time, 0 without any.
    pub newest: i64,
    /// The group of every unread chat: a notification not in it comes down.
    pub unread: Vec<i32>,
}

/// `account`'s unread chats, those with a message at `since` (Unix seconds)
/// or later whole: the person has had what came before on screen.
pub async fn unread_since<N: Network + ?Sized>(
    network: &N,
    account: &str,
    since: i64,
) -> Result<UnreadSince> {
    // The chat list first: this is asked at every message, and only the
    // new chats' histories are worth reading.
    let previews = network.chat_previews(account).await?;
    unread_among(network, account, since, &previews).await
}

/// The same of a chat list that was asked for already.
pub async fn unread_among<N: Network + ?Sized>(
    network: &N,
    account: &str,
    since: i64,
    previews: &[ChatPreview],
) -> Result<UnreadSince> {
    let all = unread(previews);
    let mut groups = Vec::new();
    let mut newest = 0;
    for chat in all.iter().filter(|chat| i64::from(chat.date) >= since) {
        if !network.notifies_of(account, &chat.id).await {
            continue;
        }
        let messages = network
            .messages(account, &chat.id, None)
            .await
            .unwrap_or_default();
        newest = newest.max(i64::from(chat.date));
        groups.push(group(account, chat, &messages));
    }
    Ok(UnreadSince {
        groups,
        newest,
        unread: all.iter().map(|chat| group_of(&chat.id)).collect(),
    })
}

/// How often a woken account's connection is looked at.
const LOOK_EVERY: Duration = Duration::from_millis(250);

/// Waits for a woken account to catch up: until its connection is `Ready`
/// and then `grace` more (for what comes right after the connect), or until
/// it cannot be (logged out, refused), or `limit` at most. `state` reads the
/// connection (an account it cannot read is waited for as if connecting);
/// `sleep` is the runtime's timer, so this crate needs none.
pub async fn caught_up<F, Fut, S, SFut>(limit: Duration, grace: Duration, mut state: F, sleep: S)
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<Connection>>,
    S: Fn(Duration) -> SFut,
    SFut: Future<Output = ()>,
{
    let end = Instant::now() + limit;
    loop {
        match state().await {
            Ok(Connection::Ready) => {
                let left = end.saturating_duration_since(Instant::now());
                sleep(grace.min(left)).await;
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
        sleep(LOOK_EVERY.min(left)).await;
    }
}

/// What a push that woke account `id` shows once it caught up: waits with
/// [`caught_up`] (the network's own
/// [`catch_up_grace`](crate::Network::catch_up_grace)), then asks
/// [`Network::notices`]. The account must be
/// open ([`Network::restore`]).
pub async fn after_catching_up<N, S, SFut>(
    network: &N,
    id: &str,
    limit: Duration,
    sleep: S,
) -> Result<Vec<NoticeGroup>>
where
    N: Network + ?Sized,
    S: Fn(Duration) -> SFut,
    SFut: Future<Output = ()>,
{
    caught_up(
        limit,
        network.catch_up_grace(),
        || network.connection(id),
        sleep,
    )
    .await;
    network.notices(id).await
}

/// The notifications that are up: the one notifier's state in a shell. The
/// shells apply every answer of [`Network::pushed`] and
/// [`Network::notices`] here and draw what it holds, and a UI-half test
/// reads it (over the mock's control port) to check notifications without
/// the operating system's; on Android a test with a device attached checks
/// the posted notifications as well.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct Shown {
    /// One group per chat, in the order they came up.
    pub groups: Vec<NoticeGroup>,
}

impl Shown {
    /// A push's groups: each replaces its chat's, or comes up. Others stay.
    pub fn apply_pushed(&mut self, groups: Vec<NoticeGroup>) {
        for group in groups {
            match self
                .groups
                .iter_mut()
                .find(|shown| shown.account == group.account && shown.chat_id == group.chat_id)
            {
                Some(shown) => *shown = group,
                None => self.groups.push(group),
            }
        }
    }

    /// `account`'s whole truth from [`Network::notices`]: its groups become
    /// these; any of its others come down. Other accounts' stay.
    pub fn apply_notices(&mut self, account: &str, groups: Vec<NoticeGroup>) {
        self.groups.retain(|shown| shown.account != account);
        self.groups.extend(groups);
    }

    /// Takes a chat's notification down (read or replied to here).
    pub fn dismiss(&mut self, account: &str, chat_id: &str) {
        self.groups
            .retain(|shown| !(shown.account == account && shown.chat_id == chat_id));
    }

    /// The notification for a chat, if one is up.
    pub fn for_chat(&self, chat_id: &str) -> Option<&NoticeGroup> {
        self.groups.iter().find(|shown| shown.chat_id == chat_id)
    }
}

#[cfg(test)]
mod tests {
    use super::{caught_up, group, group_of, incoming, unread, Shown};
    use crate::testing::{message, preview};
    use crm_chat_core::{ChatKind, Connection};
    use std::cell::Cell;
    use std::time::{Duration, Instant};

    #[test]
    fn a_chat_keeps_its_key() {
        assert_eq!(group_of("a:1"), group_of("a:1"));
        assert_ne!(group_of("a:1"), group_of("a:2"));
        assert!(group_of("whatever") >= 0);
    }

    #[test]
    fn the_key_is_the_one_the_app_has_used() {
        // FNV-1a of "a:1", masked positive: Android's notification ids
        // from before the move stay the same.
        let mut hash: u32 = 0x811c_9dc5;
        for byte in b"a:1" {
            hash ^= u32::from(*byte);
            hash = hash.wrapping_mul(0x0100_0193);
        }
        assert_eq!(group_of("a:1"), (hash & 0x7fff_ffff) as i32);
    }

    #[test]
    fn muted_read_and_saved_chats_have_no_notification() {
        let mut saved = preview("a:4", 1, false);
        saved.kind = ChatKind::Saved;
        let chats = [
            preview("a:1", 2, false),
            preview("a:2", 0, false),
            preview("a:3", 4, true),
            saved,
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
        assert_eq!(group.group, group_of("a:1"));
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
    fn at_most_five_are_shown() {
        let chat = preview("a:1", 9, false);
        let messages = (1..=9)
            .map(|n| message(&n.to_string(), n, false, &format!("m{n}")))
            .collect::<Vec<_>>();
        let group = group("a", &chat, &messages);
        let texts = group
            .notices
            .iter()
            .map(|n| n.text.as_str())
            .collect::<Vec<_>>();
        assert_eq!(texts, ["m5", "m6", "m7", "m8", "m9"]);
    }

    #[test]
    fn without_messages_the_preview_line_is_shown() {
        let chat = preview("a:1", 3, false);
        let group = group("a", &chat, &[]);
        assert_eq!(group.notices.len(), 1);
        assert_eq!(group.notices[0].text, "last line");
        assert_eq!(group.title, "Ann");
    }

    #[test]
    fn a_group_chat_says_so() {
        let mut chat = preview("a:1", 1, false);
        chat.kind = ChatKind::Group;
        assert!(group("a", &chat, &[]).is_group);
    }

    #[test]
    fn reading_from_a_notice_takes_the_incoming_ids_newest_first() {
        let messages = [
            message("1", 10, false, "a"),
            message("2", 20, true, "b"),
            message("3", 30, false, "c"),
        ];
        assert_eq!(incoming(&messages), ["3", "1"]);
    }

    /// Runs the wait with the connection going through `states`, one per
    /// look (the last one stays), and says how long it took.
    fn wait(states: &[Connection], limit: u64, grace: u64) -> (Duration, usize) {
        let looks = Cell::new(0);
        let started = Instant::now();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .expect("a runtime");
        runtime.block_on(caught_up(
            Duration::from_millis(limit),
            Duration::from_millis(grace),
            || {
                let at = looks.get();
                looks.set(at + 1);
                let state = states[at.min(states.len() - 1)];
                async move { Ok(state) }
            },
            tokio::time::sleep,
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

    #[test]
    fn the_notifier_merges_pushes_and_takes_the_whole_truth() {
        let mut shown = Shown::default();
        let one = group("a", &preview("a:1", 1, false), &[]);
        let two = group("a", &preview("a:2", 1, false), &[]);
        let other = group("b", &preview("b:1", 1, false), &[]);
        shown.apply_pushed(vec![one.clone(), other.clone()]);
        shown.apply_pushed(vec![two.clone()]);
        assert_eq!(shown.groups.len(), 3);
        let mut newer = one.clone();
        newer.title = "Ann again".into();
        shown.apply_pushed(vec![newer]);
        assert_eq!(shown.groups.len(), 3);
        assert_eq!(
            shown.for_chat("a:1").map(|g| g.title.as_str()),
            Some("Ann again")
        );
        // Account a's notices: only a:2 is still unread.
        shown.apply_notices("a", vec![two]);
        assert!(shown.for_chat("a:1").is_none());
        assert!(shown.for_chat("a:2").is_some());
        assert!(shown.for_chat("b:1").is_some(), "another account's stays");
        shown.dismiss("b", "b:1");
        assert_eq!(shown.groups.len(), 1);
    }
}
