//! Forums made and run from the app (`RunForums`), as Discord has them: a
//! new one starts with a text and a voice topic, topics stand in groups, and
//! one of posts holds each post as a topic of its own.

use crm_chat_core::{
    AdminRight, ForumRule, LiveEvent, NewTopic, TopicGroup, TopicInfo, TopicKind, Upload,
};
use crm_chat_network::{async_trait, vocabulary as v, Error, Network, Result, RunForums};

use crate::network::new_chat;
use crate::rooms::TopicKept;
use crate::world::{State, Who, A};
use crate::MockNetwork;

fn named(name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(Error::new("Give it a name"));
    }
    Ok(name.to_owned())
}

impl State {
    fn add_topic(&mut self, key: &str, name: &str, kept: TopicKept) -> Result<i32> {
        let chat = self.chat_mut(key)?;
        let topic = chat.topics.keys().max().copied().unwrap_or(0) + 1;
        chat.topics.insert(topic, name.to_owned());
        self.topic_changed(key, topic, |known| *known = kept)?;
        Ok(topic)
    }
}

impl MockNetwork {
    /// The topic `~t5` of a chat id, if it holds posts.
    pub(crate) fn holds_posts(state: &State, key: &str, thread: Option<&str>) -> Option<i32> {
        let topic = thread?.strip_prefix('t')?.parse().ok()?;
        let kept = state.chat(key).ok()?.room.topics.get(&topic)?;
        (kept.kind == TopicKind::Posts).then_some(topic)
    }

    fn running<T>(
        &self,
        id: &str,
        chat_id: &str,
        change: impl FnOnce(&mut State, &str) -> Result<T>,
    ) -> Result<T> {
        let (key, _) = self.chat(id, chat_id)?;
        self.write(|state| {
            let chat = state.chat(&key)?;
            if !chat.forum {
                return Err(Error::new("Not a forum"));
            }
            if !chat.may(A, AdminRight::Topics) {
                return Err(Error::new("This account may not do that here"));
            }
            change(state, &key)
        })
    }
}

#[async_trait]
impl RunForums for MockNetwork {
    async fn new_forum(&self, id: &str, title: &str, photo: Option<Upload>) -> Result<String> {
        let title = named(title)?;
        let chat_id = self.write(|state| {
            Self::signed_in(state, id)?;
            let key = Self::new_chat_key(state, "forum");
            let mut chat = new_chat(&key, crm_chat_core::ChatKind::Group, &title, A);
            chat.forum = true;
            state.world.chats.insert(key.clone(), chat);
            state.add_topic(&key, "general", TopicKept::default())?;
            let voice = TopicKept {
                kind: TopicKind::Voice,
                ..TopicKept::default()
            };
            state.add_topic(&key, "General", voice)?;
            state.refresh(&key);
            Ok(State::chat_id(Who::device(id), &key, None))
        })?;
        if let (Some(photo), Some(photos)) = (photo, self.own_photos()) {
            photos.add_chat_photo(id, &chat_id, photo).await?;
        }
        Ok(chat_id)
    }

    async fn forum_rule(&self, id: &str, chat_id: &str) -> Result<ForumRule> {
        let (key, _) = self.chat(id, chat_id)?;
        self.read(|state| {
            let chat = state.chat(&key)?;
            Ok(ForumRule {
                topics: chat.forum && chat.may(A, AdminRight::Topics),
                links: chat.forum && chat.may(A, AdminRight::Invite),
                delete: chat.forum && chat.owner == A,
            })
        })
    }

    async fn new_topic(&self, id: &str, chat_id: &str, topic: &NewTopic) -> Result<TopicInfo> {
        let name = named(&topic.name)?;
        self.running(id, chat_id, |state, key| {
            let groups = &state.chat(key)?.room.groups;
            if !topic.group.is_empty() && !groups.iter().any(|group| group.id == topic.group) {
                return Err(Error::new("There is no such group of topics"));
            }
            let kept = TopicKept {
                kind: topic.kind,
                group: topic.group.clone(),
                ..TopicKept::default()
            };
            let made = state.add_topic(key, &name, kept)?;
            Ok(Self::topic(state, id, state.chat(key)?, made, &name).info)
        })
    }

    async fn delete_topic(&self, id: &str, chat_id: &str, topic_id: i32) -> Result<()> {
        self.running(id, chat_id, |state, key| {
            let chat = state.chat_mut(key)?;
            let posts = chat.room.topics.iter();
            let posts = posts.filter(|(_, kept)| kept.parent == Some(topic_id));
            let mut gone: Vec<i32> = posts.map(|(topic, _)| *topic).collect();
            if chat.topics.contains_key(&topic_id) {
                gone.push(topic_id);
            }
            if gone.is_empty() {
                return Err(Error::new(format!("No topic {topic_id}")));
            }
            for topic in gone {
                let chat = state.chat_mut(key)?;
                chat.topics.remove(&topic);
                chat.room.topics.remove(&topic);
                let thread = format!("t{topic}");
                chat.messages
                    .retain(|message| message.thread.as_deref() != Some(&thread));
                state.tell_a(|_, account| {
                    Some(LiveEvent::TopicGone {
                        chat_id: State::chat_id(Who::device(account), key, None),
                        topic_id: topic,
                    })
                });
            }
            state.refresh(key);
            Ok(())
        })
    }

    async fn topic_groups(&self, id: &str, chat_id: &str) -> Result<Vec<TopicGroup>> {
        let (key, _) = self.chat(id, chat_id)?;
        self.read(|state| Ok(state.chat(&key)?.room.groups.clone()))
    }

    async fn new_topic_group(&self, id: &str, chat_id: &str, name: &str) -> Result<TopicGroup> {
        let name = named(name)?;
        self.running(id, chat_id, |state, key| {
            let groups = &mut state.chat_mut(key)?.room.groups;
            let last = groups
                .iter()
                .filter_map(|group| group.id.parse().ok())
                .max();
            let group = TopicGroup {
                id: (last.unwrap_or(0) + 1).to_string(),
                name,
            };
            groups.push(group.clone());
            Ok(group)
        })
    }

    async fn rename_topic_group(
        &self,
        id: &str,
        chat_id: &str,
        group: &str,
        name: &str,
    ) -> Result<()> {
        let name = named(name)?;
        self.running(id, chat_id, |state, key| {
            let groups = &mut state.chat_mut(key)?.room.groups;
            let known = groups.iter_mut().find(|known| known.id == group);
            let known = known.ok_or_else(|| Error::new("There is no such group of topics"))?;
            known.name = name;
            Ok(())
        })
    }

    async fn delete_topic_group(&self, id: &str, chat_id: &str, group: &str) -> Result<()> {
        self.running(id, chat_id, |state, key| {
            let room = &mut state.chat_mut(key)?.room;
            if !room.groups.iter().any(|known| known.id == group) {
                return Err(Error::new("There is no such group of topics"));
            }
            room.groups.retain(|known| known.id != group);
            let within = room.topics.iter().filter(|(_, kept)| kept.group == group);
            let within: Vec<i32> = within.map(|(topic, _)| *topic).collect();
            for topic in within {
                state.topic_changed(key, topic, |kept| kept.group.clear())?;
            }
            Ok(())
        })
    }
}

/// Whether `network` is one whose forums are run here.
pub(crate) fn runs(network: &MockNetwork) -> bool {
    network.has(v::RUN_FORUMS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crm_chat_network::{Forums, GroupAdmin};

    #[tokio::test]
    async fn a_forum_is_made_run_and_taken_down() {
        let network = crate::tests::posed("forums", crm_chat_core::Network::Discord).await;
        let photo = serde_json::from_value(serde_json::json!({
            "kind": "photo", "name": "a.jpg", "data": "aGk=",
        }));
        let made = network.new_forum("a", " Den ", Some(photo.expect("an upload")));
        let forum = made.await.expect("made");
        let rule = network.forum_rule("a", &forum).await.expect("a rule");
        assert!(rule.topics && rule.links && rule.delete);
        assert!(network.new_forum("a", " ", None).await.is_err());

        let group = network.new_topic_group("a", &forum, "Rooms").await;
        let group = group.expect("a group");
        let ideas = NewTopic {
            name: "ideas".to_owned(),
            kind: TopicKind::Posts,
            group: group.id.clone(),
        };
        let ideas = network.new_topic("a", &forum, &ideas).await.expect("made");
        assert!(ideas.posts && ideas.group == "Rooms");
        let holds = format!("{forum}~t{}", ideas.id);
        let post = serde_json::from_value(serde_json::json!({ "name": "Tea", "text": "Hot" }));
        let post = post.expect("a thread");
        let post = network.start_thread("a", &holds, &post).await;
        let post = post.expect("posted").info.id;
        let listed = |chat: String| {
            let network = &network;
            async move {
                let page = network.forum_topics("a", &chat, None).await;
                let topics = page.expect("topics").topics.into_iter();
                topics.map(|topic| topic.info.name).collect::<Vec<_>>()
            }
        };
        assert_eq!(listed(forum.clone()).await, ["general", "General", "ideas"]);
        assert_eq!(listed(holds.clone()).await, ["Tea"]);

        let renamed = network.rename_topic_group("a", &forum, &group.id, "Halls");
        renamed.await.expect("renamed");
        let moved = network.forum_topic("a", &forum, ideas.id).await;
        assert_eq!(moved.expect("still there").info.group, "Halls");
        let gone = network.delete_topic_group("a", &forum, &group.id).await;
        gone.expect("deleted");
        let ideas = network.forum_topic("a", &forum, ideas.id).await;
        let ideas = ideas.expect("still there").info;
        assert_eq!(ideas.group, "");
        let gone = network.delete_topic("a", &forum, ideas.id).await;
        gone.expect("deleted");
        assert!(network.forum_topic("a", &forum, post).await.is_err());

        assert!(network.leave_group("a", &forum).await.is_err());
        network.delete_group("a", &forum).await.expect("deleted");
        assert!(network.forum_topics("a", &forum, None).await.is_err());
    }
}
