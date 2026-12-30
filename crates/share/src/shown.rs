//! Which chats are in the chat list, count and notify, where no page runs:
//! the rule is `crm_chat_core`'s ([`ShownRules`]). The page tells the shell
//! what the person chose (`shown_rules`) and asks what was said in a chat
//! (`shown_talk`); both are kept in a file on this device, so that a push
//! that comes with the app closed goes by them too ([`count`], [`hold`]).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use crm_chat_core::{ChatPreview, NoticeGroup, ShownRules, Talk, Talked};
use crm_chat_network::{Error, Network, Result};
use serde::{Deserialize, Serialize};

use crate::{aside, Hub};

/// The file's name, in the app's data folder.
pub const FILE: &str = ".shown.json";

/// The most chats whose answer is kept; the oldest go.
const MOST: usize = 4000;

/// The longest a network is asked about one chat before a notification.
const ASKED: Duration = Duration::from_secs(8);

/// What was found out of a chat, when its newest message was of `date`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Found {
    #[serde(flatten)]
    pub talked: Talked,
    pub date: i32,
}

impl Found {
    /// What still holds of a chat whose newest message is of `date`: that
    /// somebody answered does for ever.
    fn at(self, date: i32) -> Option<Talked> {
        if self.date >= date {
            return Some(self.talked);
        }
        (self.talked.talk == Talk::Answered).then(|| Talk::Answered.into())
    }
}

/// The file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    pub rules: ShownRules,
    /// By chat id.
    pub talks: BTreeMap<String, Found>,
    /// The page that told the rules last, and which of its changes it was:
    /// two sent one after the other may come in the other order.
    page: String,
    nth: u64,
}

impl Kept {
    /// What is kept; what everybody has who chose nothing where there is no
    /// file, or none that can be read.
    pub fn read(path: &Path) -> Self {
        std::fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    fn talked(&self, chat: &ChatPreview) -> Option<Talked> {
        self.talks.get(&chat.id)?.at(chat.date)
    }
}

/// One change at a time: each reads the file and writes it whole.
fn turn() -> MutexGuard<'static, ()> {
    static TURN: Mutex<()> = Mutex::new(());
    TURN.lock().unwrap_or_else(PoisonError::into_inner)
}

fn change<T>(path: &Path, change: impl FnOnce(&mut Kept) -> T) -> Result<T> {
    let failed = |error: std::io::Error| Error::new(format!("the chat list's rules: {error}"));
    let _turn = turn();
    let mut kept = Kept::read(path);
    let before = kept.clone();
    let answer = change(&mut kept);
    if kept != before {
        if kept.talks.len() > MOST {
            let mut dates: Vec<i32> = kept.talks.values().map(|found| found.date).collect();
            dates.sort_unstable();
            let oldest = dates[dates.len() - MOST];
            kept.talks.retain(|_, found| found.date >= oldest);
        }
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).map_err(failed)?;
        }
        crm_chat_network::whole::write_newest(path, || serde_json::to_vec(&kept).ok())
            .map_err(failed)?;
    }
    Ok(answer)
}

/// `shown_rules`.
#[derive(Debug, Clone, Deserialize)]
pub struct Told {
    #[serde(flatten)]
    pub rules: ShownRules,
    #[serde(default)]
    pub page: String,
    #[serde(default)]
    pub nth: u64,
}

/// Keeps what the person chose; answers what is known of the chats.
pub(crate) async fn rules(hub: &dyn Hub, told: Told) -> Result<BTreeMap<String, Found>> {
    let path = hub.shown()?;
    aside(move || set(&path, told)).await
}

fn set(path: &Path, told: Told) -> Result<BTreeMap<String, Found>> {
    change(path, |kept| {
        if kept.page != told.page || kept.nth <= told.nth {
            kept.rules = told.rules;
            kept.page = told.page;
            kept.nth = told.nth;
        }
        kept.talks.clone()
    })
}

/// `shown_talk`: a chat, and its newest message's time.
#[derive(Debug, Clone, Deserialize)]
pub struct Asked {
    pub network: String,
    pub account: String,
    pub chat: String,
    pub date: i32,
}

/// What was said in a chat: kept, or found out now.
pub(crate) async fn talk(hub: &dyn Hub, asked: Asked) -> Result<Found> {
    let path = hub.shown()?;
    let network = hub.network(&asked.network)?;
    find(network.as_ref(), &path, &asked).await
}

async fn find(network: &dyn Network, path: &Path, asked: &Asked) -> Result<Found> {
    let talked = network.talk(&asked.account, &asked.chat).await?;
    let found = Found {
        talked,
        date: asked.date,
    };
    // What is not known now may be later.
    if talked.talk != Talk::Unknown {
        let (path, chat): (PathBuf, String) = (path.to_owned(), asked.chat.clone());
        aside(move || {
            change(&path, |kept| {
                if kept
                    .talks
                    .get(&chat)
                    .is_none_or(|before| before.date <= found.date)
                {
                    kept.talks.insert(chat, found);
                }
            })
        })
        .await?;
    }
    Ok(found)
}

/// The chats as they count for a notification: `unread` is what counts of
/// it. A chat with news since `since` (Unix seconds) is looked at where what
/// is kept does not say; what cannot be found out counts as it stands.
pub async fn count(
    network: &dyn Network,
    path: &Path,
    account: &str,
    since: i64,
    chats: &mut [ChatPreview],
) {
    let from = path.to_owned();
    let kept = aside(move || Ok(Kept::read(&from)))
        .await
        .unwrap_or_default();
    let name = network.network();
    for chat in chats {
        if chat.unread == 0 || chat.muted {
            continue;
        }
        let mut talked = kept.talked(chat);
        let asks = kept.rules.asks(name, chat) || kept.rules.counts(chat);
        // An answer long ago does not say how many are without a word.
        let stale = talked.is_none() || (kept.rules.counts(chat) && kept.fresh(chat).is_none());
        if asks && stale && network.proves_talk() && i64::from(chat.date) >= since {
            let asked = Asked {
                network: name.as_str().to_owned(),
                account: account.to_owned(),
                chat: chat.id.clone(),
                date: chat.date,
            };
            let found = tokio::time::timeout(ASKED, find(network, path, &asked)).await;
            if let Ok(Ok(found)) = found {
                talked = Some(found.talked);
            }
        }
        let Talked { talk, wordless } = talked.unwrap_or_default();
        chat.unread = kept.rules.unread(name, chat, talk, wordless);
    }
}

impl Kept {
    /// Found out of the chat as it is now.
    fn fresh(&self, chat: &ChatPreview) -> Option<&Found> {
        self.talks
            .get(&chat.id)
            .filter(|found| found.date >= chat.date)
    }

    /// Whether a private chat's push may be one that is not shown, as far as
    /// is known before the chat is looked at.
    fn doubts(&self, network: &dyn Network, chat: &str) -> bool {
        if self.rules.quiet_shares {
            return true;
        }
        let answered = self
            .talks
            .get(chat)
            .is_some_and(|found| found.talked.talk == Talk::Answered);
        network.proves_talk()
            && self.rules.sets_aside(network.network())
            && !answered
            && !self.rules.shown.iter().any(|shown| shown == chat)
    }
}

/// Takes out of a push's own notifications those that may be of a chat that
/// does not notify: the account is woken next, and tells.
pub fn hold(
    network: &dyn Network,
    path: &Path,
    groups: Vec<NoticeGroup>,
) -> (Vec<NoticeGroup>, Vec<NoticeGroup>) {
    let kept = Kept::read(path);
    groups
        .into_iter()
        .partition(|group| group.is_group || !kept.doubts(network, &group.chat_id))
}

#[cfg(test)]
mod tests {
    use crm_chat_core::{ShownRules, Talk, Talked};

    use super::{change, set, Found, Kept, Told};

    fn told(page: &str, nth: u64, quiet_shares: bool) -> Told {
        Told {
            rules: ShownRules {
                quiet_shares,
                ..ShownRules::default()
            },
            page: page.to_owned(),
            nth,
        }
    }

    #[test]
    fn the_last_choice_is_kept_whatever_order_they_come_in() {
        let folder = std::env::temp_dir().join(format!("crm-shown-{}", std::process::id()));
        let path = folder.join(super::FILE);
        assert_eq!(Kept::read(&path), Kept::default());
        set(&path, told("p", 2, true)).expect("kept");
        set(&path, told("p", 1, false)).expect("kept");
        assert!(Kept::read(&path).rules.quiet_shares);
        // Another start of the page counts anew.
        set(&path, told("q", 1, false)).expect("kept");
        assert!(!Kept::read(&path).rules.quiet_shares);
        // A damaged file is as none.
        std::fs::write(&path, b"{").expect("written");
        assert_eq!(Kept::read(&path), Kept::default());
        std::fs::remove_dir_all(folder).expect("removed");
    }

    #[test]
    fn an_answer_holds_and_silence_only_until_the_next_message() {
        let found = |talk| Found {
            talked: Talked { talk, wordless: 1 },
            date: 10,
        };
        assert_eq!(
            found(Talk::Unanswered).at(10).map(|t| t.talk),
            Some(Talk::Unanswered)
        );
        assert_eq!(found(Talk::Unanswered).at(11), None);
        assert_eq!(
            found(Talk::Answered).at(11),
            Some(Talked::from(Talk::Answered))
        );
    }

    #[test]
    fn the_oldest_go_when_there_are_too_many() {
        let folder = std::env::temp_dir().join(format!("crm-shown-many-{}", std::process::id()));
        let path = folder.join(super::FILE);
        let most = i32::try_from(super::MOST).expect("a number");
        change(&path, |kept| {
            for date in 0..most + 5 {
                let talked = Talk::Answered.into();
                kept.talks
                    .insert(format!("a:{date}"), Found { talked, date });
            }
        })
        .expect("kept");
        let kept = Kept::read(&path);
        assert_eq!(kept.talks.len(), super::MOST);
        assert!(!kept.talks.contains_key("a:4") && kept.talks.contains_key("a:5"));
        std::fs::remove_dir_all(folder).expect("removed");
    }
}
