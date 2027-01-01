//! Reading a chat to its end when the newest message is deleted. Discord goes
//! on naming a deleted message as a chat's last one, so a chat read up to the
//! newest message there is stays unread. Its own client marks such a chat read
//! up to the deleted one; so does this, once it is known that nothing in
//! between is left unread.

use std::collections::BTreeSet;

use crate::model::ClientStateCache;
use crate::snowflake::parse_id;

/// The most messages kept of a chat.
const KEPT: usize = 200;

/// The newest messages there are in a chat, as its history and what was heard
/// since have them.
#[derive(Debug, Default)]
pub struct End {
    /// The last message Discord named, there or not, that this reaches.
    upto: u64,
    /// The others' messages that are there.
    theirs: BTreeSet<u64>,
    /// The newest message of this account's own, 0 for none. Writing it read
    /// the chat up to it.
    own: u64,
    /// Nothing is there before what this has.
    whole: bool,
}

impl End {
    fn hear(&mut self, message: u64, own: bool) {
        self.upto = self.upto.max(message);
        if own {
            self.own = self.own.max(message);
            return;
        }
        self.theirs.insert(message);
        if self.theirs.len() > KEPT {
            self.theirs.pop_first();
            self.whole = false;
        }
    }

    /// Whether nothing of the others' is there past `read`.
    fn is_read_by(&self, read: u64) -> bool {
        match self.theirs.last() {
            Some(newest) => read.max(self.own) >= *newest,
            // All that was known of theirs is deleted: older ones may be left,
            // unless this account wrote after them.
            None => self.own > 0 || self.whole,
        }
    }
}

fn number(id: &str) -> Option<u64> {
    parse_id(id).ok()
}

impl ClientStateCache {
    /// The last message Discord names in a DM, group DM or channel; it may be
    /// deleted.
    pub fn last_named(&self, channel: &str) -> Option<&str> {
        if let Some(chat) = self.dialogs_and_groups.get(channel) {
            return chat.last_message_id.as_deref();
        }
        let forum = self.forums.get(self.topic_to_forum.get(channel)?)?;
        let topic = forum.topics.iter().find(|topic| topic.id == channel)?;
        topic.last_message_id.as_deref()
    }

    /// The newest page of a chat's history came: each message, and whether it
    /// is this account's own. `last` is what Discord named before it was asked
    /// for: one named since may be missing in it. `whole`: the chat has no
    /// more than this page.
    pub fn end_loaded<'a>(
        &mut self,
        channel: &str,
        last: Option<&str>,
        page: impl Iterator<Item = (&'a str, bool)>,
        whole: bool,
    ) {
        let mut end = End {
            upto: last.and_then(number).unwrap_or(0),
            whole,
            ..End::default()
        };
        for (message, own) in page {
            if let Some(message) = number(message) {
                end.hear(message, own);
            }
        }
        self.ends.insert(channel.to_owned(), end);
    }

    /// A message came after `before`, the last one named until then. An end
    /// that does not reach that one has missed some, and is given up.
    pub fn end_heard(&mut self, channel: &str, before: Option<&str>, message: &str, own: bool) {
        let (before, Some(message)) = (before.and_then(number), number(message)) else {
            return;
        };
        let Some(end) = self.ends.get_mut(channel) else {
            return;
        };
        if end.upto < before.unwrap_or(0) {
            self.ends.remove(channel);
            return;
        }
        end.hear(message, own);
    }

    pub fn end_deleted(&mut self, channel: &str, messages: &[String]) {
        if let Some(end) = self.ends.get_mut(channel) {
            for message in messages.iter().filter_map(|id| number(id)) {
                end.theirs.remove(&message);
            }
        }
    }

    /// What to mark a chat read up to, when it is read up to `message`: the
    /// last one named, if it is deleted and nothing past `message` is unread.
    pub fn read_to(&self, channel: &str, message: &str) -> String {
        let last = self.last_named(channel).and_then(|last| {
            let (last, end) = (number(last)?, self.ends.get(channel)?);
            let read = number(message)?;
            (end.upto >= last && last > read && end.is_read_by(read)).then(|| last.to_string())
        });
        last.unwrap_or_else(|| message.to_owned())
    }
}

impl ClientStateCache {
    /// What to mark a chat read up to that was opened and shows nothing of
    /// the others': the deleted message Discord still counts as unread, if
    /// there is one and nothing else is unread.
    pub fn unread_deleted(&self, channel: &str) -> Option<String> {
        let last = number(self.last_named(channel)?)?;
        let read = self.read_states.get(channel);
        let read = read.and_then(|state| number(state.last_read_message_id.as_deref()?));
        let read = read.unwrap_or(0);
        let end = self.ends.get(channel)?;
        // Its own message is no deleted one, and read by being written.
        let deleted = last > read && last > end.own && end.upto >= last;
        (deleted && end.is_read_by(read)).then(|| last.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A DM (7) and a server's channel (31), both read up to 899 and with 905
    /// named last.
    fn state() -> ClientStateCache {
        let ready = serde_json::json!({
            "v": 9, "session_id": "s", "users": [],
            "user": { "id": "1", "username": "me", "discriminator": "0", "avatar": null },
            "private_channels": [
                { "id": "7", "type": 1, "last_message_id": "905", "recipient_ids": ["2"] }],
            "guilds": [{ "id": "30",
                "properties": { "id": "30", "name": "Club", "icon": null },
                "channels": [{ "id": "31", "type": 0, "name": "general", "position": 0,
                    "last_message_id": "905" }] }],
        });
        let mut state = ClientStateCache::default();
        state.apply_ready(&serde_json::from_value(ready).expect("READY"));
        state
    }

    #[test]
    fn a_chat_is_read_to_a_deleted_message_past_the_newest_there_is() {
        for channel in ["7", "31"] {
            let mut state = state();
            assert_eq!(state.last_named(channel), Some("905"));
            // Not known yet whether 905 is there.
            assert_eq!(state.read_to(channel, "903"), "903");
            let page = [("903", false), ("902", false), ("899", false)];
            state.end_loaded(channel, Some("905"), page.into_iter(), false);
            assert_eq!(state.read_to(channel, "903"), "905");
            assert_eq!(state.read_to(channel, "902"), "902");
        }
    }

    #[test]
    fn a_message_that_is_there_is_not_read_unseen() {
        let mut state = state();
        // 905 came while the page, which is without it, was on its way.
        state.end_loaded(
            "7",
            Some("903"),
            [("903", false), ("899", false)].into_iter(),
            false,
        );
        assert_eq!(state.read_to("7", "903"), "903");

        state.end_loaded(
            "7",
            Some("905"),
            [("905", false), ("903", false)].into_iter(),
            false,
        );
        assert_eq!(state.read_to("7", "903"), "903");
        state.end_deleted("7", &["905".to_owned()]);
        assert_eq!(state.read_to("7", "903"), "905");
    }

    #[test]
    fn this_accounts_own_messages_are_not_waited_for() {
        let mut state = state();
        let page = [("904", true), ("902", false)];
        state.end_loaded("7", Some("905"), page.into_iter(), false);
        assert_eq!(state.read_to("7", "902"), "905");
        // One of theirs came after it.
        let page = [("904", false), ("903", true), ("902", false)];
        state.end_loaded("7", Some("905"), page.into_iter(), false);
        assert_eq!(state.read_to("7", "902"), "902");
        // Nothing of theirs is left of what is known, or there may be older.
        state.end_deleted("7", &["904".to_owned(), "902".to_owned()]);
        assert_eq!(state.read_to("7", "901"), "905");
        state.end_loaded("7", Some("905"), [("905", false)].into_iter(), false);
        state.end_deleted("7", &["905".to_owned()]);
        assert_eq!(state.read_to("7", "901"), "901");
    }

    #[test]
    fn only_own_messages_left_leave_a_deleted_one_to_read() {
        let mut state = state();
        assert_eq!(state.unread_deleted("7"), None);
        let own = [("903", true)];
        state.end_loaded("7", Some("905"), own.into_iter(), false);
        assert_eq!(state.unread_deleted("7").as_deref(), Some("905"));
        // One of theirs is there, unread.
        let page = [("904", false), ("903", true)];
        state.end_loaded("7", Some("905"), page.into_iter(), true);
        assert_eq!(state.unread_deleted("7"), None);
        state.end_deleted("7", &["904".to_owned()]);
        assert_eq!(state.unread_deleted("7").as_deref(), Some("905"));
        // Nothing is left at all.
        state.end_loaded("7", Some("905"), std::iter::empty(), true);
        assert_eq!(state.unread_deleted("7").as_deref(), Some("905"));
        // Read already.
        let read = state.read_states.entry("7".into()).or_default();
        read.last_read_message_id = Some("905".into());
        assert_eq!(state.unread_deleted("7"), None);
    }

    #[test]
    fn an_end_is_kept_by_what_is_heard_and_given_up_after_a_gap() {
        let mut state = state();
        state.end_loaded("7", Some("903"), [("903", false)].into_iter(), false);
        state.end_heard("7", Some("903"), "905", false);
        assert_eq!(state.read_to("7", "903"), "903");
        state.end_deleted("7", &["905".to_owned()]);
        assert_eq!(state.read_to("7", "903"), "905");

        state.end_loaded("7", Some("903"), [("903", false)].into_iter(), false);
        state.end_heard("7", Some("904"), "905", false);
        state.end_deleted("7", &["905".to_owned()]);
        assert_eq!(state.read_to("7", "903"), "903");
    }
}
