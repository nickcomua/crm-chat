//! What the person put off on this device: reminders of a chat or a
//! message, and snoozed chats. The rules and the file they are kept in, the
//! same for every network and every shell; nothing here is told to a
//! network.
//!
//! - A **reminder** fires once, at its time or at the first look after it.
//!   It then stays in the list, marked fired, until the person opens or
//!   forgets it: a notification that was missed loses nothing.
//! - A **snoozed chat** leaves the chat list until its time, or until a
//!   message from someone else arrives, whichever is first. A snooze
//!   without a time waits for the message alone.
//!
//! Times are Unix seconds. The clock is an argument everywhere.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use serde::{Deserialize, Serialize};

/// The file's name in the app's data directory.
pub const LATER_FILE: &str = "later.json";

/// A message's line is kept up to this many characters.
const TEXT_KEPT: usize = 200;

/// How far ahead a time may be: ten years, against a mistyped year.
const FARTHEST: i64 = 10 * 366 * 86_400;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reminder {
    pub id: String,
    pub account: String,
    pub chat_id: String,
    /// The message it is about; none for the chat itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_id: Option<String>,
    /// The chat's title, for the notification.
    pub title: String,
    /// The message's line; empty for a chat.
    #[serde(default)]
    pub text: String,
    pub at: i64,
    #[serde(default)]
    pub fired: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snooze {
    pub account: String,
    pub chat_id: String,
    pub title: String,
    /// When it ends by itself; none waits for a message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<i64>,
    /// The date of the chat's newest message when it was snoozed: only a
    /// later one ends the snooze.
    pub newest: i64,
}

/// Everything put off, as the page shows it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Later {
    /// Soonest first.
    #[serde(default)]
    pub reminders: Vec<Reminder>,
    #[serde(default)]
    pub snoozes: Vec<Snooze>,
    /// The number the next reminder's id is made of.
    #[serde(default)]
    pub next_id: u64,
}

/// What the page asks to change.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "_tag", rename_all_fields = "camelCase")]
pub enum LaterChange {
    Remind {
        account: String,
        chat_id: String,
        #[serde(default)]
        message_id: Option<String>,
        title: String,
        #[serde(default)]
        text: String,
        at: i64,
    },
    /// Takes a reminder off the list, fired or not.
    Forget {
        id: String,
    },
    Snooze {
        account: String,
        chat_id: String,
        title: String,
        #[serde(default)]
        until: Option<i64>,
        newest: i64,
    },
    Unsnooze {
        chat_id: String,
    },
    /// Someone else's message in a chat, with its date.
    Arrived {
        chat_id: String,
        date: i64,
    },
    /// The account was logged out: nothing of it stays on this device.
    LoggedOut {
        account: String,
    },
}

impl Later {
    /// Applies a change. An error is a sentence for the person.
    pub fn apply(&mut self, change: LaterChange, now: i64) -> Result<(), String> {
        match change {
            LaterChange::Remind {
                account,
                chat_id,
                message_id,
                title,
                text,
                at,
            } => {
                ahead(at, now)?;
                self.next_id += 1;
                self.reminders.push(Reminder {
                    id: format!("r{}", self.next_id),
                    account,
                    chat_id,
                    message_id,
                    title,
                    text: text.chars().take(TEXT_KEPT).collect(),
                    at,
                    fired: false,
                });
                self.reminders.sort_by_key(|reminder| reminder.at);
            }
            LaterChange::Forget { id } => self.reminders.retain(|reminder| reminder.id != id),
            LaterChange::Snooze {
                account,
                chat_id,
                title,
                until,
                newest,
            } => {
                if let Some(until) = until {
                    ahead(until, now)?;
                }
                self.snoozes.retain(|snooze| snooze.chat_id != chat_id);
                self.snoozes.push(Snooze {
                    account,
                    chat_id,
                    title,
                    until,
                    newest,
                });
            }
            LaterChange::Unsnooze { chat_id } => {
                self.snoozes.retain(|snooze| snooze.chat_id != chat_id);
            }
            LaterChange::Arrived { chat_id, date } => self
                .snoozes
                .retain(|snooze| snooze.chat_id != chat_id || date <= snooze.newest),
            LaterChange::LoggedOut { account } => {
                self.reminders
                    .retain(|reminder| reminder.account != account);
                self.snoozes.retain(|snooze| snooze.account != account);
            }
        }
        Ok(())
    }

    /// Ends the snoozes whose time has come. Whether any did.
    pub fn wake(&mut self, now: i64) -> bool {
        let before = self.snoozes.len();
        self.snoozes
            .retain(|snooze| snooze.until.is_none_or(|until| until > now));
        self.snoozes.len() != before
    }

    /// The reminders whose time has come, each once: they are marked fired.
    pub fn take_due(&mut self, now: i64) -> Vec<Reminder> {
        self.reminders
            .iter_mut()
            .filter(|reminder| !reminder.fired && reminder.at <= now)
            .map(|reminder| {
                reminder.fired = true;
                reminder.clone()
            })
            .collect()
    }

    /// When the next reminder fires.
    pub fn next_reminder(&self) -> Option<i64> {
        self.reminders
            .iter()
            .filter(|reminder| !reminder.fired)
            .map(|reminder| reminder.at)
            .min()
    }
}

/// A time that can still come, and is not a slip of the keyboard.
fn ahead(at: i64, now: i64) -> Result<(), String> {
    if at <= now {
        Err("Choose a time in the future".into())
    } else if at - now > FARTHEST {
        Err("Choose an earlier time".into())
    } else {
        Ok(())
    }
}

/// `Later` in its file. Every use reads and writes the file under one lock,
/// so the page, a shell's timer and a phone's alarm agree.
#[derive(Debug)]
pub struct LaterFile {
    path: PathBuf,
}

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn alone() -> MutexGuard<'static, ()> {
    ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl LaterFile {
    /// The file in the app's data directory `dir`.
    pub fn new(dir: &Path) -> Self {
        Self {
            path: dir.join(LATER_FILE),
        }
    }

    /// What is put off now; snoozes past their time are over.
    pub fn read(&self, now: i64) -> Result<Later, String> {
        let _alone = alone();
        let mut later = self.load()?;
        if later.wake(now) {
            self.save(&later)?;
        }
        Ok(later)
    }

    /// Applies a change and answers what is put off after it.
    pub fn change(&self, change: LaterChange, now: i64) -> Result<Later, String> {
        let _alone = alone();
        let mut later = self.load()?;
        let before = later.clone();
        later.wake(now);
        later.apply(change, now)?;
        if later != before {
            self.save(&later)?;
        }
        Ok(later)
    }

    /// The reminders to show now, marked fired, and when the next one is.
    pub fn take_due(&self, now: i64) -> Result<(Vec<Reminder>, Option<i64>), String> {
        let _alone = alone();
        let mut later = self.load()?;
        let due = later.take_due(now);
        if !due.is_empty() {
            self.save(&later)?;
        }
        Ok((due, later.next_reminder()))
    }

    fn load(&self) -> Result<Later, String> {
        let text = match std::fs::read_to_string(&self.path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Later::default());
            }
            Err(error) => return Err(format!("Could not read the reminders: {error}")),
        };
        serde_json::from_str(&text).or_else(|_| {
            // Unreadable: put aside, not written over.
            std::fs::rename(&self.path, self.path.with_extension("json.bad"))
                .map_err(|error| format!("Could not read the reminders: {error}"))?;
            Ok(Later::default())
        })
    }

    fn save(&self, later: &Later) -> Result<(), String> {
        let failed = |error: std::io::Error| format!("Could not keep the reminder: {error}");
        let text = serde_json::to_string(later).map_err(|error| error.to_string())?;
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir).map_err(failed)?;
        }
        // Written beside and moved over, so a stop in between loses nothing.
        let beside = self.path.with_extension("json.new");
        std::fs::write(&beside, text).map_err(failed)?;
        std::fs::rename(&beside, &self.path).map_err(failed)
    }
}

#[cfg(test)]
mod tests {
    use super::{Later, LaterChange, LaterFile, LATER_FILE};

    const NOW: i64 = 1_800_000_000;

    fn remind(chat: &str, at: i64) -> LaterChange {
        LaterChange::Remind {
            account: chat.split(':').next().unwrap_or_default().into(),
            chat_id: chat.into(),
            message_id: Some("7".into()),
            title: "Ann".into(),
            text: "call me".into(),
            at,
        }
    }

    fn snooze(chat: &str, until: Option<i64>) -> LaterChange {
        LaterChange::Snooze {
            account: chat.split(':').next().unwrap_or_default().into(),
            chat_id: chat.into(),
            title: "Ann".into(),
            until,
            newest: NOW - 100,
        }
    }

    fn with(changes: Vec<LaterChange>) -> Later {
        let mut later = Later::default();
        for change in changes {
            later.apply(change, NOW).expect("applies");
        }
        later
    }

    fn folder(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("crm-later-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn a_reminder_fires_once_at_its_time_and_stays_listed() {
        let mut later = with(vec![remind("a:1", NOW + 60), remind("a:2", NOW + 30)]);
        assert_eq!(later.next_reminder(), Some(NOW + 30));
        assert!(later.take_due(NOW + 29).is_empty());
        let due = later.take_due(NOW + 30);
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].chat_id, "a:2");
        assert!(later.take_due(NOW + 31).is_empty());
        assert_eq!(later.reminders.len(), 2);
        assert_eq!(later.next_reminder(), Some(NOW + 60));
        later
            .apply(
                LaterChange::Forget {
                    id: due[0].id.clone(),
                },
                NOW + 40,
            )
            .expect("forgets");
        assert_eq!(later.reminders.len(), 1);
    }

    #[test]
    fn a_reminder_missed_while_closed_fires_at_the_next_look() {
        let mut later = with(vec![remind("a:1", NOW + 60)]);
        assert_eq!(later.take_due(NOW + 86_400).len(), 1);
        assert_eq!(later.next_reminder(), None);
    }

    #[test]
    fn a_time_must_be_ahead() {
        let mut later = Later::default();
        assert!(later.apply(remind("a:1", NOW), NOW).is_err());
        assert!(later.apply(snooze("a:1", Some(NOW - 1)), NOW).is_err());
        assert!(later
            .apply(remind("a:1", NOW + 100 * 366 * 86_400), NOW)
            .is_err());
        assert_eq!(later, Later::default());
    }

    #[test]
    fn a_snooze_ends_at_its_time() {
        let mut later = with(vec![snooze("a:1", Some(NOW + 60)), snooze("a:2", None)]);
        assert!(!later.wake(NOW + 59));
        assert!(later.wake(NOW + 60));
        assert_eq!(later.snoozes.len(), 1);
        assert_eq!(later.snoozes[0].chat_id, "a:2");
        assert!(!later.wake(NOW + 10_000_000));
    }

    #[test]
    fn a_newer_message_ends_a_snooze_with_or_without_a_time() {
        for until in [None, Some(NOW + 60)] {
            let mut later = with(vec![snooze("a:1", until), snooze("a:2", until)]);
            let arrived = |date| LaterChange::Arrived {
                chat_id: "a:1".into(),
                date,
            };
            // The message it was snoozed on, reported again.
            later.apply(arrived(NOW - 100), NOW).expect("applies");
            assert_eq!(later.snoozes.len(), 2);
            later.apply(arrived(NOW - 99), NOW).expect("applies");
            assert_eq!(later.snoozes.len(), 1);
            assert_eq!(later.snoozes[0].chat_id, "a:2");
        }
    }

    #[test]
    fn snoozing_again_replaces_the_time() {
        let later = with(vec![snooze("a:1", None), snooze("a:1", Some(NOW + 60))]);
        assert_eq!(later.snoozes.len(), 1);
        assert_eq!(later.snoozes[0].until, Some(NOW + 60));
    }

    #[test]
    fn a_logout_takes_the_accounts_own() {
        let mut later = with(vec![
            remind("a:1", NOW + 60),
            remind("b:1", NOW + 60),
            snooze("a:1", None),
            snooze("b:1", None),
        ]);
        later
            .apply(
                LaterChange::LoggedOut {
                    account: "a".into(),
                },
                NOW,
            )
            .expect("applies");
        assert_eq!(later.reminders.len(), 1);
        assert_eq!(later.reminders[0].chat_id, "b:1");
        assert_eq!(later.snoozes.len(), 1);
        assert_eq!(later.snoozes[0].chat_id, "b:1");
    }

    #[test]
    fn the_file_survives_a_restart() {
        let dir = folder("restart");
        let file = LaterFile::new(&dir);
        file.change(remind("a:1", NOW + 60), NOW).expect("reminds");
        file.change(snooze("a:1", Some(NOW + 90)), NOW)
            .expect("snoozes");
        let again = LaterFile::new(&dir);
        let later = again.read(NOW + 10).expect("reads");
        assert_eq!((later.reminders.len(), later.snoozes.len()), (1, 1));
        let (due, next) = again.take_due(NOW + 61).expect("due");
        assert_eq!((due.len(), next), (1, None));
        assert!(again.take_due(NOW + 62).expect("due").0.is_empty());
        assert!(again.read(NOW + 90).expect("reads").snoozes.is_empty());
        // An id is never given twice.
        let after = again.change(remind("a:2", NOW + 200), NOW + 100);
        assert_eq!(after.expect("reminds").reminders[1].id, "r2");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_unreadable_file_is_put_aside() {
        let dir = folder("bad");
        std::fs::create_dir_all(&dir).expect("folder");
        std::fs::write(dir.join(LATER_FILE), "{ not json").expect("write");
        let file = LaterFile::new(&dir);
        assert_eq!(file.read(NOW).expect("reads"), Later::default());
        assert!(dir.join("later.json.bad").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_page_reads_and_writes_camel_case() {
        let change: LaterChange = serde_json::from_str(
            r#"{"_tag":"Remind","account":"a","chatId":"a:1","messageId":"7","title":"Ann","text":"hi","at":1800000060}"#,
        )
        .expect("decodes");
        let json = serde_json::to_string(&with(vec![change])).expect("encodes");
        assert_eq!(
            json,
            r#"{"reminders":[{"id":"r1","account":"a","chatId":"a:1","messageId":"7","title":"Ann","text":"hi","at":1800000060,"fired":false}],"snoozes":[],"nextId":1}"#
        );
    }
}
