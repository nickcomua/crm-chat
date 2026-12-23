//! What A finds again outside its chats: mentions of it, messages it kept,
//! its notes on people, and what a group plans.
//!
//! - The mentions are the messages of all A's chats that mention it, but
//!   for those dropped from the list, two a page.
//! - The test forum plans one thing, "Test lunch", an hour after it is
//!   first asked for; B comes.

use std::collections::{BTreeMap, BTreeSet};

use async_trait::async_trait;
use crm_chat_core::{LiveEvent, NewEvent, NotedMessage, NotedPage, PlannedEvent};
use crm_chat_network::vocabulary as v;
use crm_chat_network::{
    Error, GroupEvents, KeptMessages, MentionsInbox, OwnNames, PersonNotes, Result,
};
use serde::{Deserialize, Serialize};

use crate::world::{keys, ChatData, Msg, State, Who, A};
use crate::{format, MockNetwork};

/// How many messages a page has.
const PAGE: usize = 2;

/// What the account has for it.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Found {
    /// Mentions taken off the list, and messages kept (last kept first):
    /// their chats' keys and ids.
    pub dropped: BTreeSet<(String, u64)>,
    pub kept: Vec<(String, u64)>,
    pub notes: BTreeMap<String, String>,
    /// A's own name in a group, by its key.
    #[serde(default)]
    pub names: BTreeMap<String, String>,
    /// Each group's plans, by its key.
    pub events: BTreeMap<String, Vec<PlannedEvent>>,
}

fn bad(text: impl Into<String>) -> Error {
    Error::new(text)
}

impl State {
    fn noted(&self, chat: &ChatData, m: &Msg, who: Who) -> NotedMessage {
        let topic = m.thread.as_deref().and_then(|t| t.strip_prefix('t'));
        let topic = topic
            .and_then(|t| t.parse().ok())
            .and_then(|t| chat.topics.get(&t));
        NotedMessage {
            chat_id: Self::chat_id(who, &chat.key, m.thread.as_deref()),
            title: match topic {
                Some(name) => format!("{name} · {}", chat.title_for(who.user)),
                None => chat.title_for(who.user),
            },
            message: self.view_message(chat, m, who),
        }
    }

    fn mentions<'a>(&'a self, who: Who<'a>) -> Vec<(&'a ChatData, &'a Msg)> {
        let mut found: Vec<_> = self
            .world
            .chats
            .values()
            .filter(|chat| chat.is_of(who))
            .flat_map(|chat| chat.messages.iter().map(move |m| (chat, m)))
            .filter(|(chat, m)| {
                m.from != A
                    && !m.deleted
                    && format::mentions_a(&m.entities)
                    && !self.world.found.dropped.contains(&(chat.key.clone(), m.id))
            })
            .collect();
        found.sort_by_key(|(_, m)| std::cmp::Reverse((m.date, m.id)));
        found
    }

    fn noted_page(
        &self,
        found: &[(&ChatData, &Msg)],
        from: Option<&str>,
        who: Who,
    ) -> Result<NotedPage> {
        let from: usize = from.map_or(Ok(0), str::parse).map_err(|_| bad("No page"))?;
        let next = from + PAGE;
        Ok(NotedPage {
            messages: found
                .iter()
                .skip(from)
                .take(PAGE)
                .map(|(chat, m)| self.noted(chat, m, who))
                .collect(),
            next: (next < found.len()).then(|| next.to_string()),
        })
    }

    /// A group's plans; the test forum's is made when first asked for.
    pub(crate) fn plans(&mut self, key: &str) -> Result<&mut Vec<PlannedEvent>> {
        self.chat(key)?;
        let start = self.now() + 3600;
        let plans = self.world.found.events.entry(key.to_owned());
        Ok(plans.or_insert_with(|| {
            let lunch = PlannedEvent {
                id: "1".into(),
                title: "Test lunch".into(),
                description: "Bring something to eat".into(),
                place: "General".into(),
                start,
                end: Some(start + 3600),
                on: false,
                coming: 1,
                mine: false,
            };
            (key == keys::FORUM).then_some(lunch).into_iter().collect()
        }))
    }
}

#[async_trait]
impl MentionsInbox for MockNetwork {
    async fn mentions_of_me(&self, id: &str, from: Option<&str>) -> Result<NotedPage> {
        self.read(|state| {
            Self::signed_in(state, id)?;
            let who = Who::device(id);
            state.noted_page(&state.mentions(who), from, who)
        })
    }

    async fn drop_mention(&self, id: &str, message_id: &str) -> Result<()> {
        self.write(|state| {
            Self::signed_in(state, id)?;
            let who = Who::device(id);
            let found = state
                .mentions(who)
                .into_iter()
                .find(|(chat, m)| state.view_message(chat, m, who).id == message_id)
                .map(|(chat, m)| (chat.key.clone(), m.id));
            state.world.found.dropped.extend(found);
            Ok(())
        })
    }
}

#[async_trait]
impl KeptMessages for MockNetwork {
    async fn kept_messages(&self, id: &str, from: Option<&str>) -> Result<NotedPage> {
        self.read(|state| {
            Self::signed_in(state, id)?;
            let kept: Vec<_> = state
                .world
                .found
                .kept
                .iter()
                .filter_map(|(key, m)| {
                    let chat = state.world.chats.get(key)?;
                    Some((chat, chat.msg(*m).filter(|m| !m.deleted)?))
                })
                .collect();
            state.noted_page(&kept, from, Who::device(id))
        })
    }

    async fn keep_message(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
        keep: bool,
    ) -> Result<()> {
        let (key, _) = self.chat(id, chat_id)?;
        let message = crate::world::mid(message_id)?;
        self.write(|state| {
            if state.chat(&key)?.msg(message).is_none() {
                return Err(bad(format!("No message {message_id}")));
            }
            let kept = &mut state.world.found.kept;
            kept.retain(|known| *known != (key.clone(), message));
            if keep {
                kept.insert(0, (key, message));
            }
            Ok(())
        })
    }
}

#[async_trait]
impl PersonNotes for MockNetwork {
    async fn person_note(&self, id: &str, user: &str) -> Result<String> {
        self.read(|state| {
            Self::signed_in(state, id)?;
            Ok(state
                .world
                .found
                .notes
                .get(user)
                .cloned()
                .unwrap_or_default())
        })
    }

    async fn set_person_note(&self, id: &str, user: &str, text: &str) -> Result<()> {
        self.write(|state| {
            Self::signed_in(state, id)?;
            let notes = &mut state.world.found.notes;
            match text.trim() {
                "" => notes.remove(user),
                text => notes.insert(user.into(), text.into()),
            };
            // The account's other devices hear of it.
            state.tell_a(|_, account| {
                (account == id).then(|| LiveEvent::PersonNote {
                    user: user.into(),
                    text: text.trim().into(),
                })
            });
            Ok(())
        })
    }
}

#[async_trait]
impl OwnNames for MockNetwork {
    async fn own_name_in(&self, id: &str, chat_id: &str) -> Result<String> {
        let (key, _) = self.chat(id, chat_id)?;
        Ok(self.read(|state| {
            let names = &state.world.found.names;
            names.get(&key).cloned().unwrap_or_default()
        }))
    }

    async fn set_own_name_in(&self, id: &str, chat_id: &str, name: &str) -> Result<()> {
        let (key, _) = self.chat(id, chat_id)?;
        self.write(|state| {
            state.world.found.names.insert(key, name.into());
            Ok(())
        })
    }
}

#[async_trait]
impl GroupEvents for MockNetwork {
    async fn group_events(&self, id: &str, chat_id: &str) -> Result<Vec<PlannedEvent>> {
        let (key, _) = self.chat(id, chat_id)?;
        self.write(|state| {
            let now = state.now();
            let mut plans = state.plans(&key)?.clone();
            plans.retain(|plan| plan.end.is_none_or(|end| end > now));
            for plan in &mut plans {
                plan.on = plan.start <= now;
            }
            Ok(plans)
        })
    }

    async fn join_event(&self, id: &str, chat_id: &str, event: &str, come: bool) -> Result<()> {
        let (key, _) = self.chat(id, chat_id)?;
        self.write(|state| {
            let plan = state.plans(&key)?.iter_mut().find(|plan| plan.id == event);
            let plan = plan.ok_or_else(|| bad("There is no such event"))?;
            if plan.mine != come {
                plan.mine = come;
                plan.coming += if come { 1 } else { -1 };
            }
            Ok(())
        })
    }

    fn makes_events(&self) -> bool {
        self.has(v::MAKE_EVENTS)
    }

    async fn make_event(&self, id: &str, chat_id: &str, event: &NewEvent) -> Result<()> {
        let (key, _) = self.chat(id, chat_id)?;
        self.write(|state| {
            let title = event.title.trim();
            if title.is_empty() {
                return Err(bad("An event needs a name"));
            }
            if event.start <= state.now() || event.end.is_some_and(|end| end <= event.start) {
                return Err(bad("An event starts later than now, and ends after that"));
            }
            let plans = state.plans(&key)?;
            plans.push(PlannedEvent {
                id: format!("{}", plans.len() + 1),
                title: title.to_owned(),
                description: event.description.trim().to_owned(),
                place: event.place.trim().to_owned(),
                start: event.start,
                end: event.end,
                ..PlannedEvent::default()
            });
            plans.sort_by_key(|plan| plan.start);
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crm_chat_core::NewThread;
    use crm_chat_network::peer::{Conversation, Peer};
    use crm_chat_network::Network;

    async fn online(name: &str) -> (MockNetwork, std::path::PathBuf) {
        let root =
            std::env::temp_dir().join(format!("crm-chat-mock-inbox-{name}-{}", std::process::id()));
        let network = MockNetwork::new(root.clone());
        network.restore().await.expect("restored");
        (network, root)
    }

    fn texts(page: &NotedPage) -> Vec<&str> {
        let texts = page.messages.iter().map(|m| m.message.text.as_str());
        texts.collect()
    }

    #[tokio::test]
    async fn mentions_come_in_pages_and_can_be_dropped() {
        let (network, root) = online("mentions").await;
        let group = Conversation::Group("Test group".into());
        let b = network.peer_b();
        for text in ["@a one", "none", "@a two", "@a three"] {
            b.send(&group, text).await.expect("sent");
        }
        let inbox = network.mentions_inbox().expect("an inbox");
        let first = inbox.mentions_of_me(A, None).await.expect("a page");
        assert_eq!(texts(&first), ["@a three", "@a two"]);
        assert_eq!(first.messages[0].chat_id, "a:g");
        assert_eq!(first.messages[0].title, "Test group");
        let rest = inbox.mentions_of_me(A, first.next.as_deref()).await;
        let rest = rest.expect("a page");
        assert_eq!((texts(&rest), &rest.next), (vec!["@a one"], &None));
        let dropped = &first.messages[1].message.id;
        inbox.drop_mention(A, dropped).await.expect("dropped");
        let left = inbox.mentions_of_me(A, None).await.expect("a page");
        assert_eq!(texts(&left), ["@a three", "@a one"]);
        std::fs::remove_dir_all(root).ok();
    }

    #[tokio::test]
    async fn a_message_is_kept_until_it_is_not() {
        let (network, root) = online("kept").await;
        let group = Conversation::Group("Test group".into());
        let b = network.peer_b();
        let sent = b.send(&group, "keep me").await.expect("sent");
        let kept = network.kept().expect("kept messages");
        kept.keep_message(A, "a:g", &sent, true)
            .await
            .expect("kept");
        let page = kept.kept_messages(A, None).await.expect("a page");
        assert_eq!(texts(&page), ["keep me"]);
        kept.keep_message(A, "a:g", &sent, false)
            .await
            .expect("let go");
        let page = kept.kept_messages(A, None).await.expect("a page");
        assert!(page.messages.is_empty());
        std::fs::remove_dir_all(root).ok();
    }

    #[tokio::test]
    async fn notes_plans_and_threads() {
        let (network, root) = online("plans").await;
        let notes = network.person_notes().expect("notes");
        assert_eq!(notes.person_note(A, "b").await, Ok(String::new()));
        notes
            .set_person_note(A, "b", "met in May")
            .await
            .expect("set");
        assert_eq!(notes.person_note(A, "b").await, Ok("met in May".into()));

        let events = network.events().expect("events");
        assert_eq!(events.group_events(A, "a:g").await, Ok(Vec::new()));
        events
            .join_event(A, "a:f", "1", true)
            .await
            .expect("coming");
        let plans = events.group_events(A, "a:f").await.expect("plans");
        assert_eq!((plans.len(), plans[0].coming, plans[0].mine), (1, 2, true));
        let mut supper = NewEvent {
            title: " Supper ".into(),
            start: plans[0].start + 7200,
            ..NewEvent::default()
        };
        events.make_event(A, "a:g", &supper).await.expect("made");
        let made = events.group_events(A, "a:g").await.expect("plans");
        assert_eq!((made.len(), made[0].title.as_str()), (1, "Supper"));
        supper.end = Some(supper.start - 1);
        assert!(events.make_event(A, "a:g", &supper).await.is_err());

        let forums = network.forums().expect("forums");
        assert!(forums.starts_threads());
        let thread = NewThread {
            name: "Lunch".into(),
            message: None,
            text: "Where to?".into(),
        };
        let topic = forums
            .start_thread(A, "a:f~t1", &thread)
            .await
            .expect("a thread");
        assert_eq!(topic.info.name, "Lunch");
        assert_eq!(topic.last.expect("its message").text, "Where to?");
        std::fs::remove_dir_all(root).ok();
    }
}
