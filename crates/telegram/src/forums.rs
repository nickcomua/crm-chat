//! How many messages of a forum are unread: as many as its topics have.
//!
//! Telegram keeps how far a forum is read apart from how far each topic is,
//! and TDLib counts the forum's unread messages by the forum's own mark alone.
//! Read by topics, as everybody reads it, that number only grows; and the
//! forum marked read leaves each topic unread
//! (`integration/networks/examples/forum_read.rs` measures it). So the
//! topics are counted here, and reading the one reads the other.
//!
//! The counts are asked of Telegram once for a forum that has something
//! unread, and followed from TDLib's updates since. They are kept in the
//! account's folder: the row then says after a restart what it said before,
//! also without a network.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crm_chat_core::TopicState;
use serde::{Deserialize, Serialize};
use tdlib_rs::enums::{self, MessageTopic, Update};
use tdlib_rs::{functions, types};

use super::{public_error, rt, Client, Shared};

/// The file of the counts, in the account's folder.
const FILE: &str = "forums.json";
/// The most pages of topics counted: a thousand topics.
const PAGES: usize = 10;
/// Between two forums that are counted.
const PAUSE: Duration = Duration::from_millis(300);
/// How often a forum that could not be counted is tried.
const TRIES: u32 = 3;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Topic {
    unread: i32,
    /// Read up to this message.
    read: i64,
    /// Its newest message.
    last: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Forum {
    topics: BTreeMap<i32, Topic>,
    /// It has more topics than were counted.
    #[serde(default)]
    more: bool,
    /// Counted since the app started.
    #[serde(skip)]
    fresh: bool,
    /// TDLib's own number when the row was last made, and how many messages
    /// came since: more than that came while nobody was told.
    #[serde(skip)]
    told: Option<i32>,
    #[serde(skip)]
    heard: i32,
}

impl Forum {
    fn unread(&self) -> i32 {
        self.topics
            .values()
            .fold(0, |sum, topic| sum.saturating_add(topic.unread))
    }
}

#[derive(Default)]
struct Account {
    forums: HashMap<i64, Forum>,
    opened: bool,
    changed: bool,
    /// Forums to count, and how often each was tried.
    wanted: HashMap<i64, u32>,
    counting: bool,
}

/// By TDLib client.
#[derive(Default)]
pub(crate) struct Forums(Mutex<HashMap<i32, Account>>);

impl Forums {
    fn with<T>(&self, client_id: i32, f: impl FnOnce(&mut Account) -> T) -> T {
        let mut all = self.0.lock().expect("forums");
        f(all.entry(client_id).or_default())
    }

    /// What the row of a forum says is unread, where TDLib says `raw`, and
    /// whether there may be more.
    pub(crate) fn row(&self, client_id: i32, chat_id: i64, raw: i32) -> (i32, bool) {
        self.with(client_id, |account| {
            let Some(forum) = account.forums.get_mut(&chat_id) else {
                if raw > 0 {
                    account.wanted.entry(chat_id).or_default();
                }
                return (raw, false);
            };
            let missed = forum
                .told
                .is_some_and(|told| raw > told.saturating_add(forum.heard));
            forum.told = Some(raw);
            forum.heard = 0;
            let unread = forum.unread();
            if missed || (!forum.fresh && (raw > 0 || unread > 0)) {
                account.wanted.entry(chat_id).or_default();
            }
            (unread, forum.more && unread > 0)
        })
    }

    /// What is unread of a topic, where it is counted here and not about to
    /// be counted anew.
    pub(crate) fn topic(&self, client_id: i32, chat_id: i64, topic: i32) -> Option<i32> {
        self.with(client_id, |account| {
            let topic = account.forums.get(&chat_id)?.topics.get(&topic)?;
            let asked = account.wanted.contains_key(&chat_id);
            (topic.unread == 0 || !asked).then_some(topic.unread)
        })
    }

    fn knows(&self, client_id: i32, chat_id: i64) -> bool {
        self.with(client_id, |account| account.forums.contains_key(&chat_id))
    }

    /// Somebody wrote in a topic.
    fn heard(&self, client_id: i32, chat_id: i64, topic: i32, message: i64) {
        self.with(client_id, |account| {
            let Some(forum) = account.forums.get_mut(&chat_id) else {
                return;
            };
            forum.heard += 1;
            let known = forum.topics.entry(topic).or_default();
            // One that was counted with the topic's page already is not
            // counted twice.
            if message > known.last {
                known.last = message;
                known.unread += i32::from(message > known.read);
                account.changed = true;
            }
        });
    }

    /// A topic was read up to a message, here or on another device.
    fn read(&self, client_id: i32, chat_id: i64, topic: i32, upto: i64) {
        self.with(client_id, |account| {
            let forum = account.forums.get_mut(&chat_id);
            let Some(known) = forum.and_then(|forum| forum.topics.get_mut(&topic)) else {
                return;
            };
            if upto <= known.read {
                return;
            }
            known.read = upto;
            account.changed = true;
            if upto >= known.last {
                known.unread = 0;
            } else if known.unread > 0 {
                // How many are left only Telegram knows.
                account.wanted.entry(chat_id).or_default();
            }
        });
    }

    /// Messages were deleted: unread ones may be among them.
    fn deleted(&self, client_id: i32, chat_id: i64) {
        self.with(client_id, |account| {
            let forum = account.forums.get(&chat_id);
            if forum.is_some_and(|forum| forum.unread() > 0) {
                account.wanted.entry(chat_id).or_default();
            }
        });
    }

    /// The topics as Telegram lists them: `whole` when these are all, else
    /// those of some page. Answers the topics that are not as they were.
    fn learn(
        &self,
        client_id: i32,
        chat_id: i64,
        topics: &[(i32, Topic)],
        whole: Option<bool>,
    ) -> Vec<i32> {
        self.with(client_id, |account| {
            if whole.is_none() && !account.forums.contains_key(&chat_id) {
                // A part of the topics is not the forum.
                return Vec::new();
            }
            let forum = account.forums.entry(chat_id).or_default();
            let before = forum.unread();
            let mut changed = Vec::new();
            for (id, told) in topics {
                let known = forum.topics.get(id).copied().unwrap_or_default();
                let now = newer(known, *told);
                if known.unread != now.unread {
                    changed.push(*id);
                }
                forum.topics.insert(*id, now);
            }
            if let Some(more) = whole {
                let ids: HashSet<i32> = topics.iter().map(|(id, _)| *id).collect();
                forum.topics.retain(|id, _| ids.contains(id));
                forum.more = more;
                forum.fresh = true;
            }
            account.changed |= !changed.is_empty() || before != forum.unread() || whole.is_some();
            changed
        })
    }

    /// The newest message of a forum all of whose topics are read.
    fn read_whole(&self, client_id: i32, chat_id: i64) -> Option<i64> {
        self.with(client_id, |account| {
            let forum = account.forums.get(&chat_id)?;
            (forum.fresh && !forum.more && forum.unread() == 0)
                .then(|| forum.topics.values().map(|topic| topic.last).max())
                .flatten()
                .filter(|last| *last > 0)
        })
    }

    /// The next forum to count; `None` ends the counting.
    fn next(&self, client_id: i32) -> Option<(i64, u32)> {
        self.with(client_id, |account| {
            let next = account.wanted.keys().next().copied();
            let next = next.and_then(|chat| account.wanted.remove_entry(&chat));
            account.counting = next.is_some();
            next
        })
    }
}

/// What is so of a topic where an answer may be older than what TDLib told
/// since.
fn newer(known: Topic, told: Topic) -> Topic {
    let read = known.read.max(told.read);
    let last = known.last.max(told.last);
    Topic {
        unread: if read >= last {
            0
        } else if known.last > told.last && known.read >= told.read {
            known.unread
        } else {
            told.unread
        },
        read,
        last,
    }
}

fn counted(topic: &types::ForumTopic, unread: i32) -> (i32, Topic) {
    let last = topic.last_message.as_ref().map_or(0, |last| last.id);
    let read = topic.last_read_inbox_message_id;
    (topic.info.forum_topic_id, Topic { unread, read, last })
}

/// The topic of a forum's message.
pub(crate) fn topic_of(message: &types::Message) -> i32 {
    match message.topic_id {
        Some(MessageTopic::Forum(ref forum)) => forum.forum_topic_id,
        _ => GENERAL,
    }
}

/// The topic every forum has.
const GENERAL: i32 = 1;

/// Follows what TDLib tells of forums.
pub(crate) fn record(shared: &Shared, client_id: i32, update: &Update) {
    let forums = &shared.forums;
    match update {
        Update::NewMessage(new) if !new.message.is_outgoing => {
            let message = &new.message;
            forums.heard(client_id, message.chat_id, topic_of(message), message.id);
        }
        // Who writes in a topic has read it: TDLib takes it so too.
        Update::NewMessage(new) if new.message.sending_state.is_none() => {
            let message = &new.message;
            forums.read(client_id, message.chat_id, topic_of(message), message.id);
        }
        Update::MessageSendSucceeded(sent) => {
            let message = &sent.message;
            forums.read(client_id, message.chat_id, topic_of(message), message.id);
        }
        Update::ForumTopic(update) => {
            let upto = update.last_read_inbox_message_id;
            forums.read(client_id, update.chat_id, update.forum_topic_id, upto);
        }
        Update::DeleteMessages(update) if update.is_permanent => {
            forums.deleted(client_id, update.chat_id);
        }
        _ => {}
    }
}

/// Topics from a page that was asked for by the page of this app.
pub(crate) fn listed(
    shared: &Shared,
    client_id: i32,
    chat_id: i64,
    topics: &[(types::ForumTopic, i32)],
    all: bool,
) {
    let told: Vec<_> = topics
        .iter()
        .map(|(topic, unread)| counted(topic, *unread))
        .collect();
    let changed = shared
        .forums
        .learn(client_id, chat_id, &told, all.then_some(false));
    if !changed.is_empty() {
        crate::live::row_changed(shared, client_id, chat_id);
    }
}

/// Every topic of a forum, and whether it has more than were asked for.
async fn all_topics(
    chat_id: i64,
    client_id: i32,
) -> Result<(Vec<(types::ForumTopic, i32)>, bool), String> {
    let mut all = Vec::new();
    let mut from = (0, 0, 0);
    for _ in 0..PAGES {
        let enums::ForumTopics::ForumTopics(page) = functions::get_forum_topics(
            chat_id,
            String::new(),
            0,
            false,
            false,
            from.0,
            from.1,
            from.2,
            crate::threads::TOPICS_PAGE,
            client_id,
        )
        .await
        .map_err(public_error)?;
        let next = crate::threads::cursor(&page);
        let empty = page.topics.is_empty();
        for topic in page.topics {
            let unread = crate::threads::topic_unread(&topic, chat_id, client_id).await;
            all.push((topic, unread));
        }
        match next {
            Some(next) if !empty => from = crate::threads::parse_cursor(&next)?,
            _ => return Ok((all, false)),
        }
    }
    Ok((all, true))
}

/// Counts a forum, and tells the page of the topics that are not as it has
/// them, and of the row.
async fn count(shared: &Shared, client_id: i32, chat_id: i64) -> Result<(), String> {
    let (topics, more) = all_topics(chat_id, client_id).await?;
    let told: Vec<_> = topics
        .iter()
        .map(|(topic, unread)| counted(topic, *unread))
        .collect();
    let changed = shared.forums.learn(client_id, chat_id, &told, Some(more));
    let states = topics
        .iter()
        .filter(|(topic, _)| changed.contains(&topic.info.forum_topic_id))
        .map(|(topic, _)| {
            let id = topic.info.forum_topic_id;
            let state = TopicState {
                pinned: topic.is_pinned,
                read_inbox: topic.last_read_inbox_message_id.to_string(),
                mentions: topic.unread_mention_count.max(0),
                muted: topic.notification_settings.mute_for > 0,
                follows_mute: topic.notification_settings.use_default_mute_for,
                uncounted: false,
                unread: shared.forums.topic(client_id, chat_id, id),
                unread_at_least: false,
            };
            (id, state)
        })
        .collect();
    crate::live::topics_changed(shared, client_id, chat_id, states);
    Ok(())
}

impl Client {
    /// Counts the forums whose number is not known yet, one after another,
    /// while the page goes on. The rows change as each is counted.
    pub(crate) fn count_forums(&self, client_id: i32) {
        let start = self.shared.forums.with(client_id, |account| {
            let start = !account.counting && !account.wanted.is_empty();
            account.counting |= start;
            start
        });
        if !start || !self.connected(client_id) {
            if start {
                self.shared
                    .forums
                    .with(client_id, |account| account.counting = false);
            }
            return;
        }
        let shared = Arc::clone(&self.shared);
        rt::detach(async move {
            while let Some((chat_id, tried)) = shared.forums.next(client_id) {
                if let Err(error) = count(&shared, client_id, chat_id).await {
                    crate::diag!("a forum was not counted: {error}");
                    if tried + 1 < TRIES {
                        rt::sleep(PAUSE * 10 * (tried + 1)).await;
                        shared.forums.with(client_id, |account| {
                            account.wanted.insert(chat_id, tried + 1);
                        });
                    }
                }
                rt::sleep(PAUSE).await;
            }
        });
    }

    /// Reads every topic of a forum that was marked read. Telegram has them
    /// unread still when the forum itself is read.
    pub(crate) async fn read_topics(&self, client_id: i32, chat_id: i64) -> Result<(), String> {
        let (topics, more) = all_topics(chat_id, client_id).await?;
        for (topic, unread) in &topics {
            let Some(last) = &topic.last_message else {
                continue;
            };
            if *unread == 0 && last.id <= topic.last_read_inbox_message_id {
                continue;
            }
            functions::view_messages(
                chat_id,
                vec![last.id],
                Some(enums::MessageSource::ForumTopicHistory),
                true,
                client_id,
            )
            .await
            .map_err(public_error)?;
        }
        let told: Vec<_> = topics
            .iter()
            .map(|(topic, unread)| counted(topic, *unread))
            .collect();
        let forums = &self.shared.forums;
        forums.learn(client_id, chat_id, &told, Some(more));
        for (id, topic) in told {
            forums.read(client_id, chat_id, id, topic.last);
        }
        crate::live::row_changed(&self.shared, client_id, chat_id);
        Ok(())
    }

    /// Messages of a forum were read without a word of their topics, as from
    /// a notification: they are read in those too.
    pub(crate) async fn read_in_topics(
        &self,
        client_id: i32,
        chat_id: i64,
        ids: &[i64],
    ) -> Result<(), String> {
        if !self.shared.forums.knows(client_id, chat_id) {
            return Ok(());
        }
        let mut upto = BTreeMap::new();
        for id in ids {
            if let Ok(enums::Message::Message(message)) =
                functions::get_message(chat_id, *id, client_id).await
            {
                let last = upto.entry(topic_of(&message)).or_insert(*id);
                *last = (*last).max(*id);
            }
        }
        for (topic, last) in upto {
            let source = Some(enums::MessageSource::ForumTopicHistory);
            functions::view_messages(chat_id, vec![last], source, true, client_id)
                .await
                .map_err(public_error)?;
            self.shared.forums.read(client_id, chat_id, topic, last);
        }
        crate::live::row_changed(&self.shared, client_id, chat_id);
        Ok(())
    }

    /// After a topic was read up to `upto`: its notifications go, which TDLib
    /// takes away with the forum alone, and with the last unread topic the
    /// forum is read too, for this account's other devices.
    pub(crate) async fn topic_was_read(
        &self,
        client_id: i32,
        chat_id: i64,
        topic: i32,
        upto: i64,
    ) -> Result<(), String> {
        self.shared.forums.read(client_id, chat_id, topic, upto);
        crate::live::row_changed(&self.shared, client_id, chat_id);
        for (group, notification) in self.topic_notices(client_id, chat_id, topic, upto) {
            let _ = functions::remove_notification(group, notification, client_id).await;
        }
        let Some(last) = self.shared.forums.read_whole(client_id, chat_id) else {
            return Ok(());
        };
        let unread = match functions::get_chat(chat_id, client_id).await {
            Ok(enums::Chat::Chat(chat)) => chat.unread_count,
            Err(_) => 0,
        };
        if unread > 0 {
            functions::view_messages(chat_id, vec![last], None, true, client_id)
                .await
                .map_err(public_error)?;
        }
        Ok(())
    }
}

/// Reads what was kept of the last start, once.
pub(crate) async fn open(shared: &Shared, account_dir: &Path, client_id: i32) {
    let known = shared.forums.with(client_id, |account| {
        std::mem::replace(&mut account.opened, true)
    });
    if known {
        return;
    }
    let path = account_dir.join(FILE);
    let kept = rt::blocking(move || {
        let text = std::fs::read_to_string(path).ok()?;
        serde_json::from_str::<HashMap<i64, Forum>>(&text).ok()
    })
    .await;
    shared.forums.with(client_id, |account| {
        for (chat, forum) in kept.unwrap_or_default() {
            account.forums.entry(chat).or_insert(forum);
        }
    });
}

/// Keeps the counts, when they changed.
pub(crate) async fn save(shared: &Shared, account_dir: &Path, client_id: i32) {
    let json = shared.forums.with(client_id, |account| {
        (account.opened && std::mem::take(&mut account.changed))
            .then(|| serde_json::to_string(&account.forums).ok())
            .flatten()
    });
    let Some(json) = json else {
        return;
    };
    let path = account_dir.join(FILE);
    rt::blocking(move || {
        // Written beside it first: half a file would be none.
        let next = path.with_extension("json.new");
        if std::fs::write(&next, json).is_ok() {
            let _ = std::fs::rename(&next, &path);
        }
    })
    .await;
}

#[cfg(test)]
mod tests {
    use super::{newer, Forums, Topic};

    const CHAT: i64 = -100;

    fn topic(unread: i32, read: i64, last: i64) -> Topic {
        Topic { unread, read, last }
    }

    fn counted(topics: &[(i32, Topic)]) -> Forums {
        let forums = Forums::default();
        forums.learn(1, CHAT, topics, Some(false));
        forums
    }

    #[test]
    fn the_row_has_what_its_topics_have() {
        // As the owner saw it: TDLib said 18 of a forum with one unread.
        let forums = Forums::default();
        assert_eq!(forums.row(1, CHAT, 18), (18, false));
        assert_eq!(forums.next(1), Some((CHAT, 0)), "it is to be counted");
        forums.learn(
            1,
            CHAT,
            &[(1, topic(0, 9, 9)), (2, topic(1, 5, 10))],
            Some(false),
        );
        assert_eq!(forums.row(1, CHAT, 18), (1, false));
        // Its topic is read: TDLib's number stays, the row's goes.
        forums.read(1, CHAT, 2, 10);
        assert_eq!(forums.row(1, CHAT, 18), (0, false));
        assert_eq!(forums.read_whole(1, CHAT), Some(10));
        // What is new counts from there.
        forums.heard(1, CHAT, 1, 11);
        assert_eq!(forums.row(1, CHAT, 19), (1, false));
        assert_eq!(forums.topic(1, CHAT, 1), Some(1));
        assert_eq!(forums.read_whole(1, CHAT), None);
        assert_eq!(forums.next(1), None, "nothing is asked again");
    }

    #[test]
    fn messages_nobody_told_of_are_counted_anew() {
        let forums = counted(&[(2, topic(0, 5, 5))]);
        assert_eq!(forums.row(1, CHAT, 0), (0, false));
        forums.heard(1, CHAT, 2, 6);
        assert_eq!(forums.row(1, CHAT, 1), (1, false));
        assert_eq!(forums.next(1), None);
        // A long time without a network: TDLib's number alone jumps.
        assert_eq!(forums.row(1, CHAT, 40), (1, false));
        assert_eq!(forums.next(1), Some((CHAT, 0)));
    }

    #[test]
    fn a_topic_read_in_part_is_asked_for() {
        let forums = counted(&[(2, topic(3, 5, 8))]);
        forums.read(1, CHAT, 2, 6);
        assert_eq!(forums.next(1), Some((CHAT, 0)));
        // An older word of the mark changes nothing.
        forums.read(1, CHAT, 2, 5);
        assert_eq!(forums.next(1), None);
    }

    #[test]
    fn a_late_answer_takes_nothing_back() {
        // Read here meanwhile.
        assert_eq!(newer(topic(0, 9, 9), topic(2, 5, 9)), topic(0, 9, 9));
        // Written meanwhile.
        assert_eq!(newer(topic(3, 5, 10), topic(2, 5, 9)), topic(3, 5, 10));
        // The answer is the newer one.
        assert_eq!(newer(topic(0, 9, 9), topic(2, 9, 11)), topic(2, 9, 11));
    }

    #[test]
    fn one_page_of_topics_is_not_the_forum() {
        let forums = Forums::default();
        forums.learn(1, CHAT, &[(2, topic(1, 5, 6))], None);
        assert_eq!(forums.row(1, CHAT, 7), (7, false));
        let forums = counted(&[(2, topic(1, 5, 6)), (3, topic(1, 5, 7))]);
        forums.learn(1, CHAT, &[(2, topic(0, 6, 6))], None);
        assert_eq!(forums.row(1, CHAT, 7), (1, false));
    }
}
