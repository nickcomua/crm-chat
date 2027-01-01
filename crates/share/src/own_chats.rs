//! The same group or channel in several of one's own accounts, where no page
//! runs (`docs/plans/own-accounts.md`): one notification for all of them,
//! though each account is told by itself, minutes apart; none for what one
//! own account writes to another. Which chats are the same is the core's rule
//! ([`crm_chat_core::One`]); whose the accounts are, and which of them each
//! chat is written as, the page tells with `own_chats` (`web/src/ones.ts`).
//! The table and what was shown wait in files on this device. Neither has a
//! message's words.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use crm_chat_core::{Network, Notice, NoticeGroup, One};
use crm_chat_network::notices::group_of;
use crm_chat_network::{Error, Result};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::{aside, Hub};

/// The table's file, in the app's data folder.
pub const FILE: &str = ".own-chats.json";

/// The file of what was shown, beside it.
const SHOWN: &str = ".own-shown.json";

/// As many of a chat's last messages as one account may lag behind another.
const MESSAGES: usize = 50;

/// As many chats as are kept; those shown longest ago go.
const CHATS: usize = 300;

/// A chat list may lag behind the push that told of a message: a chat it
/// does not have as unread is not read yet for this many seconds.
const LISTED: i64 = 60;

/// One of one's own accounts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Own {
    pub network: String,
    /// Its user's id at the network.
    pub user: String,
}

/// An account's chat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Member {
    pub account: String,
    pub chat: String,
}

/// `own_chats`: what the page knows of one's own accounts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Table {
    /// By the account's id. One that is here twice is left out.
    pub accounts: BTreeMap<String, Own>,
    /// The chats several of them are in, by [`One::name`]; the account the
    /// chat is written as is the first.
    pub chats: BTreeMap<String, Vec<Member>>,
}

/// A message some account's notification showed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Seen {
    date: i32,
    /// Of its words, which are not kept.
    text: u64,
    /// The same words in the same second, as many times as one account had
    /// them.
    times: usize,
}

/// What an account has of a chat.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Had {
    chat: String,
    /// When the newest message it told of was written; 0: none yet.
    newest: i32,
}

/// What was shown of a chat.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Shown {
    messages: Vec<Seen>,
    /// The accounts it came to.
    chats: BTreeMap<String, Had>,
    /// Whose message put the notification up, while it is; and when.
    by: Option<String>,
    at: i64,
}

type ShownAll = BTreeMap<String, Shown>;

/// A notification as the app shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Told {
    #[serde(flatten)]
    pub group: NoticeGroup,
    /// Several own accounts have the chat: its name for all of them. It has
    /// one notification, known by this and by `group`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub all: Option<String>,
    /// With `all`: every message in it was told before, by whichever account.
    /// Their ids are each account's own and say nothing here.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub old: bool,
}

/// One change at a time: each reads the files and writes them whole.
fn turn() -> MutexGuard<'static, ()> {
    static TURN: Mutex<()> = Mutex::new(());
    TURN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What a file has; nothing when it cannot be read as ours: then the accounts
/// notify each for itself, as they do without it.
fn kept<T: DeserializeOwned + Default>(path: &Path) -> T {
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn keep(path: &Path, value: &impl Serialize) -> Result<()> {
    let failed =
        |error: std::io::Error| Error::new(format!("one's own chats were not kept: {error}"));
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(failed)?;
    }
    crm_chat_network::whole::write_newest(path, || serde_json::to_vec(value).ok()).map_err(failed)
}

/// FNV-1a: the same in every process and version of the app.
fn hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// `own_chats`' arguments: the table, the start of the page that tells it, and
/// which of its changes this is. Two on their way may overtake each other.
#[derive(Debug, Clone, Deserialize)]
pub struct News {
    #[serde(flatten)]
    table: Table,
    page: String,
    nth: u64,
}

pub(crate) async fn run(hub: &dyn Hub, told: News) -> Result<()> {
    static LAST: Mutex<BTreeMap<PathBuf, (String, u64)>> = Mutex::new(BTreeMap::new());
    let path: PathBuf = hub.own_chats()?;
    aside(move || {
        let _turn = turn();
        let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
        let this = (told.page, told.nth);
        if last
            .get(&path)
            .is_some_and(|last| last.0 == this.0 && last.1 > this.1)
        {
            return Ok(());
        }
        keep(&path, &told.table)?;
        last.insert(path, this);
        Ok(())
    })
    .await
}

impl Table {
    /// The users of one's other accounts on the account's network.
    fn others<'a>(&'a self, account: &'a str, own: &'a Own) -> impl Iterator<Item = &'a str> {
        self.accounts
            .iter()
            .filter(move |(id, other)| id.as_str() != account && other.network == own.network)
            .map(|(_, other)| other.user.as_str())
    }
}

fn is_by(notice: &Notice, user: &str) -> bool {
    let sender = &notice.sender_id;
    !user.is_empty() && sender.strip_prefix("user:").unwrap_or(sender) == user
}

/// Notes `notices`, all of one account's notification, as shown; those that
/// were already make no sound. How many are new.
fn note(shown: &mut Shown, notices: &mut [Notice]) -> usize {
    let mut fresh = 0;
    let mut here: BTreeMap<(i32, u64), usize> = BTreeMap::new();
    for notice in notices {
        let key = (notice.date, hash(&notice.text));
        let times = here.entry(key).or_default();
        *times += 1;
        let known = shown
            .messages
            .iter_mut()
            .find(|seen| (seen.date, seen.text) == key);
        match known {
            Some(seen) if seen.times >= *times => {
                notice.silent = true;
                continue;
            }
            Some(seen) => seen.times = *times,
            None => shown.messages.push(Seen {
                date: key.0,
                text: key.1,
                times: 1,
            }),
        }
        fresh += 1;
    }
    let over = shown.messages.len().saturating_sub(MESSAGES);
    shown.messages.drain(..over);
    fresh
}

/// The notifications of `groups`, which some account of `network` has to
/// show, as they are for all of one's own accounts. `data` is the app's data
/// folder, `now` in Unix seconds.
pub fn gather(data: &Path, network: Network, groups: Vec<NoticeGroup>, now: i64) -> Vec<Told> {
    let _turn = turn();
    let table: Table = kept(&data.join(FILE));
    let several = |account: &str, own: &Own| table.others(account, own).next().is_some();
    if !groups.iter().any(|group| {
        let own = table.accounts.get(&group.account);
        own.is_some_and(|own| several(&group.account, own))
    }) {
        return groups.into_iter().map(alone).collect();
    }
    let path = data.join(SHOWN);
    let mut all: ShownAll = kept(&path);
    let told = groups
        .into_iter()
        .filter_map(|group| gather_one(&table, &mut all, network, group, now))
        .collect();
    while all.len() > CHATS {
        let Some(oldest) = all.iter().min_by_key(|(_, shown)| shown.at) else {
            break;
        };
        let oldest = oldest.0.clone();
        all.remove(&oldest);
    }
    // Not kept, the accounts notify each for itself.
    if let Err(error) = keep(&path, &all) {
        eprintln!("{error}");
    }
    told
}

/// A notification of one account's chat, as it is.
pub fn alone(group: NoticeGroup) -> Told {
    Told {
        group,
        all: None,
        old: false,
    }
}

impl Shown {
    /// Whether `account` has told of the newest message shown: what it says
    /// is read is all of it. Another may be ahead of it.
    fn is_all_of(&self, account: &str) -> bool {
        let newest = self.messages.iter().map(|seen| seen.date).max();
        let had = self.chats.get(account).map_or(0, |had| had.newest);
        newest.is_none_or(|newest| newest <= had)
    }
}

fn gather_one(
    table: &Table,
    all: &mut ShownAll,
    network: Network,
    mut group: NoticeGroup,
    now: i64,
) -> Option<Told> {
    let (Some(own), Some(one)) = (table.accounts.get(&group.account), group.one.clone()) else {
        return Some(alone(group));
    };
    if one.is_own(table.others(&group.account, own)) {
        group.notices.clear();
        return Some(alone(group));
    }
    let name = match one {
        One::Group { .. } => one.name(network, &own.user)?,
        // Somebody else's chat with each account is another chat.
        One::With { .. } => return Some(alone(group)),
    };
    group.notices.retain(|notice| {
        !table
            .others(&group.account, own)
            .any(|user| is_by(notice, user))
    });
    let shown = all.entry(name.clone()).or_default();
    let had = shown.chats.entry(group.account.clone()).or_default();
    had.chat.clone_from(&group.chat_id);
    for notice in &group.notices {
        had.newest = had.newest.max(notice.date);
    }
    let members = table.chats.get(&name);
    let several = members.is_some_and(|members| members.len() > 1) || shown.chats.len() > 1;
    let fresh = note(shown, &mut group.notices);
    if !several {
        return Some(alone(group));
    }
    let up = shown.by.as_deref();
    if group.notices.is_empty() {
        if !shown.is_all_of(&group.account) {
            // Another account has a newer one, still to be read.
            return None;
        }
        shown.by = None;
    } else if fresh == 0 && up != Some(group.account.as_str()) {
        // Another account showed all of it, or it was read there.
        return None;
    } else {
        shown.by = Some(group.account.clone());
        shown.at = now;
    }
    group.group = group_of(&name);
    // It opens, and is answered, as the account the chat is written as.
    if let Some(chosen) = members.and_then(|members| members.first()) {
        group.account.clone_from(&chosen.account);
        group.chat_id.clone_from(&chosen.chat);
    }
    Some(Told {
        group,
        all: Some(name),
        old: fresh == 0,
    })
}

/// The notifications for all accounts whose chats `account` had to the last
/// message and which are not among its `unread` ones ([`group_of`]) any more: each without a
/// notice, to come down.
pub fn read_since(data: &Path, account: &str, unread: &[i32], now: i64) -> Vec<Told> {
    let _turn = turn();
    let path = data.join(SHOWN);
    let mut all: ShownAll = kept(&path);
    let mut down = Vec::new();
    for (name, shown) in &mut all {
        let Some(chat) = shown.chats.get(account).map(|had| had.chat.clone()) else {
            continue;
        };
        if shown.by.is_none()
            || unread.contains(&group_of(&chat))
            || !shown.is_all_of(account)
            || now - shown.at < LISTED
        {
            continue;
        }
        shown.by = None;
        down.push(Told {
            group: NoticeGroup {
                account: account.to_owned(),
                group: group_of(name),
                chat_id: chat,
                title: String::new(),
                is_group: true,
                one: None,
                notices: Vec::new(),
            },
            all: Some(name.clone()),
            old: false,
        });
    }
    if !down.is_empty() {
        if let Err(error) = keep(&path, &all) {
            eprintln!("{error}");
        }
    }
    down
}

/// Each account's chat of the one called `name`; first the one it is written
/// as.
pub fn members(data: &Path, name: &str) -> Vec<Member> {
    let _turn = turn();
    let table: Table = kept(&data.join(FILE));
    let shown: ShownAll = kept(&data.join(SHOWN));
    let mut members = table.chats.get(name).cloned().unwrap_or_default();
    for (account, had) in shown.get(name).iter().flat_map(|shown| &shown.chats) {
        // Not one that was taken away since.
        let known = members.iter().any(|member| &member.account == account);
        if !known && table.accounts.contains_key(account) {
            members.push(Member {
                account: account.clone(),
                chat: had.chat.clone(),
            });
        }
    }
    members
}

/// The notification of the chat called `name` is down: it was read or
/// answered from there.
pub fn came_down(data: &Path, name: &str) {
    let _turn = turn();
    let path = data.join(SHOWN);
    let mut all: ShownAll = kept(&path);
    let Some(shown) = all.get_mut(name) else {
        return;
    };
    shown.by = None;
    if let Err(error) = keep(&path, &all) {
        eprintln!("{error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(PathBuf);

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const NAME: &str = "telegram g -1001";

    /// Accounts `a` (user 1) and `b` (user 2), both in the group -1001, which
    /// is written as `b`; `c` is alone on its network.
    fn folder(test: &str) -> Folder {
        let path = std::env::temp_dir().join(format!("crm-chat-own-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        let own = |network: &str, user: &str| Own {
            network: network.into(),
            user: user.into(),
        };
        let member = |account: &str| Member {
            account: account.into(),
            chat: format!("{account}:-1001"),
        };
        let table = Table {
            accounts: BTreeMap::from([
                ("a".into(), own("telegram", "1")),
                ("b".into(), own("telegram", "2")),
                ("c".into(), own("discord", "2")),
            ]),
            chats: BTreeMap::from([(NAME.into(), vec![member("b"), member("a")])]),
        };
        keep(&path.join(FILE), &table).expect("the table is kept");
        Folder(path)
    }

    fn notice(date: i32, sender: &str, text: &str) -> Notice {
        Notice {
            id: date,
            date,
            sender: "Ann".into(),
            sender_id: format!("user:{sender}"),
            thread: None,
            text: text.into(),
            label: false,
            silent: false,
        }
    }

    fn group(account: &str, one: Option<One>, notices: Vec<Notice>) -> NoticeGroup {
        NoticeGroup {
            account: account.into(),
            group: 7,
            chat_id: format!("{account}:-1001"),
            title: "Team".into(),
            is_group: true,
            one,
            notices,
        }
    }

    fn team(account: &str, notices: Vec<Notice>) -> NoticeGroup {
        group(account, One::group("-1001"), notices)
    }

    fn tell(folder: &Folder, group: NoticeGroup, now: i64) -> Vec<Told> {
        gather(&folder.0, Network::Telegram, vec![group], now)
    }

    #[test]
    fn a_message_two_accounts_have_notifies_once_as_the_one_it_is_written_as() {
        let folder = folder("once");
        let first = tell(&folder, team("a", vec![notice(10, "9", "hello")]), 10);
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].all.as_deref(), Some(NAME));
        assert_eq!(first[0].group.account, "b");
        assert_eq!(first[0].group.chat_id, "b:-1001");
        assert_eq!(first[0].group.group, group_of(NAME));
        assert!(!first[0].group.notices[0].silent);
        // Minutes later the other account's push.
        assert_eq!(
            tell(&folder, team("b", vec![notice(10, "9", "hello")]), 300),
            []
        );
        // It has a newer one, too: the same notification, a sound for that.
        let both = vec![notice(10, "9", "hello"), notice(400, "9", "news")];
        let next = tell(&folder, team("b", both), 400);
        assert_eq!(next[0].group.group, first[0].group.group);
        assert!(!next[0].old);
        let silent: Vec<bool> = next[0].group.notices.iter().map(|one| one.silent).collect();
        assert_eq!(silent, [true, false]);
    }

    #[test]
    fn the_same_words_twice_in_a_second_are_two_messages() {
        let folder = folder("twice");
        tell(&folder, team("a", vec![notice(10, "9", "ok")]), 10);
        let two = || vec![notice(10, "9", "ok"), notice(10, "9", "ok")];
        assert_eq!(tell(&folder, team("b", two()), 11).len(), 1);
        assert_eq!(tell(&folder, team("a", two()), 12), []);
    }

    #[test]
    fn read_as_one_account_it_comes_down_and_stays_so() {
        let folder = folder("read");
        tell(&folder, team("a", vec![notice(10, "9", "hello")]), 10);
        let down = tell(&folder, team("a", Vec::new()), 20);
        assert_eq!(down[0].all.as_deref(), Some(NAME));
        assert!(down[0].group.notices.is_empty());
        assert_eq!(
            tell(&folder, team("b", vec![notice(10, "9", "hello")]), 30),
            []
        );
    }

    #[test]
    fn an_account_that_is_behind_takes_no_newer_message_down() {
        let folder = folder("behind");
        tell(&folder, team("a", vec![notice(10, "9", "old")]), 10);
        let both = vec![notice(10, "9", "old"), notice(20, "9", "new")];
        assert_eq!(tell(&folder, team("b", both), 20).len(), 1);
        assert_eq!(tell(&folder, team("a", Vec::new()), 21), []);
        assert_eq!(read_since(&folder.0, "a", &[], 200), []);
        assert_eq!(read_since(&folder.0, "b", &[], 200).len(), 1);
    }

    #[test]
    fn a_chat_list_without_it_takes_it_down_once_it_had_time_to_have_it() {
        let folder = folder("list");
        tell(&folder, team("a", vec![notice(10, "9", "hello")]), 10);
        let chat = group_of("a:-1001");
        assert_eq!(read_since(&folder.0, "a", &[], 30), []);
        assert_eq!(read_since(&folder.0, "a", &[chat], 100), []);
        // An account it did not come to says nothing of it.
        assert_eq!(read_since(&folder.0, "b", &[], 100), []);
        let down = read_since(&folder.0, "a", &[], 100);
        assert_eq!(down.len(), 1);
        assert_eq!(down[0].group.group, group_of(NAME));
        assert_eq!(read_since(&folder.0, "a", &[], 200), []);
    }

    #[test]
    fn own_accounts_never_notify_each_other() {
        let folder = folder("own");
        let direct = group("a", One::with("2"), vec![notice(10, "2", "to myself")]);
        assert!(tell(&folder, direct, 10)[0].group.notices.is_empty());
        let in_group = team("a", vec![notice(10, "2", "mine"), notice(11, "9", "hers")]);
        let told = tell(&folder, in_group, 11);
        assert_eq!(told[0].group.notices.len(), 1);
        assert_eq!(told[0].group.notices[0].text, "hers");
    }

    #[test]
    fn other_chats_stay_as_they_are() {
        let folder = folder("other");
        let bob = group("a", One::with("9"), vec![notice(10, "9", "hi")]);
        assert_eq!(tell(&folder, bob.clone(), 10), [alone(bob)]);
        let small = group("a", None, vec![notice(10, "9", "hi")]);
        assert_eq!(tell(&folder, small.clone(), 10), [alone(small)]);
        let only = NoticeGroup {
            account: "c".into(),
            ..team("c", vec![notice(10, "2", "hi")])
        };
        let told = gather(&folder.0, Network::Discord, vec![only.clone()], 10);
        assert_eq!(told, [alone(only)]);
    }

    #[test]
    fn a_group_the_page_has_not_seen_twice_yet_is_one_all_the_same() {
        let folder = folder("new");
        let new = |account: &str, date| {
            group(account, One::group("-5"), vec![notice(date, "9", "first")])
        };
        assert_eq!(tell(&folder, new("a", 10), 10)[0].all, None);
        assert_eq!(tell(&folder, new("b", 10), 20), []);
    }

    #[test]
    fn it_is_answered_as_the_chosen_account_and_read_as_all() {
        let folder = folder("answer");
        tell(&folder, team("a", vec![notice(10, "9", "hello")]), 10);
        let accounts: Vec<String> = members(&folder.0, NAME)
            .into_iter()
            .map(|one| one.account)
            .collect();
        assert_eq!(accounts, ["b", "a"]);
        came_down(&folder.0, NAME);
        // It is down: the list has nothing to take down.
        assert_eq!(read_since(&folder.0, "a", &[], 100), []);
    }

    #[test]
    fn no_file_has_words() {
        let folder = folder("words");
        tell(&folder, team("a", vec![notice(10, "9", "a secret")]), 10);
        let file = std::fs::read_to_string(folder.0.join(SHOWN)).expect("kept");
        assert!(!file.contains("secret") && !file.contains("Ann"), "{file}");
    }
}
