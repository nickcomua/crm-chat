//! Groups kept together in a community, each with a group for announcements
//! that everyone in the community is in. None is there from the start: A
//! makes one, or B does. The world's operations:
//!
//! | operation | body | answer |
//! |---|---|---|
//! | `community` | `{title, group, room}` | `{}`: B makes two groups in a new community, `group` with A and `room` without |
//! | `end_community` | `{group}` | `{}`: B ends the community of the group of that title |

use async_trait::async_trait;
use crm_chat_core::{
    ChatKind, ChatPreview, Community, CommunityGroup, CommunityPlace, Joined, NamedCommunity,
};
use crm_chat_network::{Communities, Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::control::arg;
use crate::network::{drop_member_event, join, new_chat};
use crate::world::{State, Who, A, B};
use crate::MockNetwork;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Roof {
    pub id: String,
    pub title: String,
    pub description: String,
    pub owner: String,
    /// The keys of its groups, the one for announcements first.
    pub groups: Vec<String>,
}

fn bad(text: &str) -> Error {
    Error::new(text)
}

/// A community's own id, as the page has it.
fn shown(id: &str, roof: &Roof) -> String {
    State::chat_id(Who::device(id), &roof.id, None)
}

impl State {
    fn roof(&self, key: &str) -> Option<&Roof> {
        let has = |roof: &&Roof| roof.groups.iter().any(|group| group == key);
        self.world.communities.iter().find(has)
    }

    /// The community of the group, which `user` looks after.
    fn own_roof(&mut self, key: &str, user: &str) -> Result<&mut Roof> {
        let has = |roof: &&mut Roof| roof.groups.iter().any(|group| group == key);
        let roof = self.world.communities.iter_mut().find(has);
        let roof = roof.ok_or_else(|| bad("This group is in no community"))?;
        if roof.owner != user {
            return Err(bad("Only the community's admins can do this"));
        }
        Ok(roof)
    }

    fn new_group(&mut self, title: &str, owner: &str) -> Result<String> {
        let title = title.trim();
        if title.is_empty() {
            return Err(bad("It needs a name"));
        }
        let key = MockNetwork::new_chat_key(self, "group");
        let mut chat = new_chat(&key, ChatKind::Group, title, owner);
        self.world.seq += 1;
        chat.last_seq = self.world.seq;
        self.world.chats.insert(key.clone(), chat);
        Ok(key)
    }

    /// Everyone in the group hears the community's announcements.
    fn gather(&mut self, news: &str, group: &str) -> Result<()> {
        for user in self.chat(group)?.members.clone() {
            let chat = self.chat_mut(news)?;
            if !chat.members.contains(&user) {
                chat.members.push(user.clone());
                chat.users.entry(user).or_default();
            }
        }
        self.refresh(news);
        Ok(())
    }

    /// `owner` makes a community of a group of its own.
    pub(crate) fn make_roof(
        &mut self,
        key: &str,
        owner: &str,
        title: &str,
        description: &str,
    ) -> Result<()> {
        let chat = self.chat(key)?;
        if chat.kind != ChatKind::Group || chat.owner != owner || self.roof(key).is_some() {
            return Err(bad("A community is made of a group of your own"));
        }
        let news = self.new_group(title, owner)?;
        self.gather(&news, key)?;
        self.world.communities.push(Roof {
            id: format!("community{news}"),
            title: title.trim().to_owned(),
            description: description.trim().to_owned(),
            owner: owner.to_owned(),
            groups: vec![news, key.to_owned()],
        });
        Ok(())
    }

    /// Another group in the community; answers its key.
    pub(crate) fn make_group_in(
        &mut self,
        beside: &str,
        owner: &str,
        title: &str,
    ) -> Result<String> {
        self.own_roof(beside, owner)?;
        let key = self.new_group(title, owner)?;
        self.own_roof(beside, owner)?.groups.push(key.clone());
        self.refresh(&key);
        Ok(key)
    }

    /// Its groups stay, but for the one for announcements.
    pub(crate) fn end_roof(&mut self, key: &str, owner: &str) -> Result<()> {
        let ended = self.own_roof(key, owner)?.id.clone();
        let at = self
            .world
            .communities
            .iter()
            .position(|roof| roof.id == ended);
        let Some(at) = at else { return Ok(()) };
        let news = self.world.communities.remove(at).groups.swap_remove(0);
        let accounts: Vec<String> = self.world.sessions.keys().cloned().collect();
        for account in accounts {
            drop_member_event(self, &account, &news);
        }
        self.world.chats.remove(&news);
        Ok(())
    }
}

/// The world's operations of the module's table; `None` for any other.
pub(crate) fn world_op(network: &MockNetwork, op: &str, body: &Value) -> Option<Result<Value>> {
    let done = match op {
        "community" => network.write(|state| {
            let key = state.new_group(&arg::<String>(body, "group")?, B)?;
            state.put_in(&key, Who::user(B), A)?;
            state.make_roof(&key, B, &arg::<String>(body, "title")?, "")?;
            state.make_group_in(&key, B, &arg::<String>(body, "room")?)?;
            Ok(())
        }),
        "end_community" => network.write(|state| {
            let title: String = arg(body, "group")?;
            let mut chats = state.world.chats.values();
            let chat = chats.find(|chat| chat.title == title);
            let key = chat.ok_or_else(|| bad("No such group"))?.key.clone();
            state.end_roof(&key, B)
        }),
        _ => return None,
    };
    Some(done.map(|()| json!({})))
}

#[async_trait]
impl Communities for MockNetwork {
    async fn community_of(&self, id: &str, chat_id: &str) -> Result<CommunityPlace> {
        let (key, _) = self.chat(id, chat_id)?;
        self.read(|state| {
            let Some(roof) = state.roof(&key) else {
                if state.chat(&key)?.owner != A {
                    return Ok(CommunityPlace::default());
                }
                let own = state
                    .world
                    .communities
                    .iter()
                    .filter(|roof| roof.owner == A);
                return Ok(CommunityPlace {
                    community: None,
                    own: own
                        .map(|roof| NamedCommunity {
                            id: shown(id, roof),
                            title: roof.title.clone(),
                        })
                        .collect(),
                    may_make: true,
                });
            };
            let groups = roof.groups.iter().enumerate().filter_map(|(at, key)| {
                let chat = state.chat(key).ok()?;
                Some(CommunityGroup {
                    id: State::chat_id(Who::device(id), key, None),
                    title: chat.title.clone(),
                    members: Some(chat.members.len() as i32),
                    joined: chat.members.iter().any(|member| member == A),
                    announcements: at == 0,
                })
            });
            Ok(CommunityPlace {
                community: Some(Community {
                    id: shown(id, roof),
                    title: roof.title.clone(),
                    description: roof.description.clone(),
                    runs: roof.owner == A,
                    groups: groups.collect(),
                }),
                ..CommunityPlace::default()
            })
        })
    }

    async fn make_community(
        &self,
        id: &str,
        chat_id: &str,
        title: &str,
        description: &str,
    ) -> Result<()> {
        let (key, _) = self.chat(id, chat_id)?;
        self.write(|state| state.make_roof(&key, A, title, description))
    }

    async fn put_in_community(&self, id: &str, chat_id: &str, community: &str) -> Result<()> {
        let (key, _) = self.chat(id, chat_id)?;
        self.write(|state| {
            if state.roof(&key).is_some() || state.chat(&key)?.owner != A {
                return Err(bad("Only a group of your own, in no community yet"));
            }
            let mut roofs = state.world.communities.iter_mut();
            let roof = roofs.find(|roof| roof.owner == A && shown(id, roof) == community);
            let roof = roof.ok_or_else(|| bad("There is no such community"))?;
            roof.groups.push(key.clone());
            let news = roof.groups[0].clone();
            state.gather(&news, &key)
        })
    }

    async fn take_out_of_community(&self, id: &str, chat_id: &str) -> Result<()> {
        let (key, _) = self.chat(id, chat_id)?;
        self.write(|state| {
            let roof = state.own_roof(&key, A)?;
            if roof.groups[0] == key {
                return Err(bad("The announcements stay with their community"));
            }
            roof.groups.retain(|group| *group != key);
            Ok(())
        })
    }

    async fn make_community_group(
        &self,
        id: &str,
        chat_id: &str,
        title: &str,
    ) -> Result<ChatPreview> {
        let (key, _) = self.chat(id, chat_id)?;
        self.write(|state| {
            let made = state.make_group_in(&key, A, title)?;
            Ok(state.preview(state.chat(&made)?, Who::device(id)))
        })
    }

    async fn join_community_group(&self, id: &str, chat_id: &str, group: &str) -> Result<Joined> {
        let (key, _) = self.chat(id, chat_id)?;
        let (group, _) = self.chat(id, group)?;
        self.write(|state| {
            let roof = state.roof(&key);
            if !roof.is_some_and(|roof| roof.groups.contains(&group)) {
                return Err(bad("That group is not in this community"));
            }
            join(state, id, &group)
        })
    }

    async fn end_community(&self, id: &str, chat_id: &str) -> Result<()> {
        let (key, _) = self.chat(id, chat_id)?;
        self.write(|state| state.end_roof(&key, A))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crm_chat_core::Network as Pose;
    use crm_chat_network::{GroupAdmin, Network};

    #[tokio::test]
    async fn a_group_comes_under_a_roof_and_leaves_it() {
        let root = std::env::temp_dir().join(format!("crm-chat-mock-roof-{}", std::process::id()));
        let network = MockNetwork::posing_as(root.clone(), Pose::WhatsApp);
        network.restore().await.expect("restored");
        let made = network.create_group(A, "Beams", &[]).await.expect("made");
        let roofs = network.communities().expect("communities");
        let place = roofs.community_of(A, &made.id).await.expect("a place");
        assert!(place.community.is_none() && place.own.is_empty() && place.may_make);

        let make = roofs.make_community(A, &made.id, " Roof ", "Up there");
        make.await.expect("made");
        let tiles = roofs.make_community_group(A, &made.id, "Tiles").await;
        let tiles = tiles.expect("made");
        let place = roofs.community_of(A, &tiles.id).await.expect("a place");
        let roof = place.community.expect("a community");
        let titles: Vec<_> = roof.groups.iter().map(|one| one.title.as_str()).collect();
        assert_eq!(titles, ["Roof", "Beams", "Tiles"]);
        assert!(roof.runs && roof.groups[0].announcements);

        roofs
            .take_out_of_community(A, &made.id)
            .await
            .expect("taken out");
        let news = &roof.groups[0].id;
        assert!(roofs.take_out_of_community(A, news).await.is_err());
        let place = roofs.community_of(A, &made.id).await.expect("a place");
        assert_eq!((place.own.len(), place.own[0].id == roof.id), (1, true));
        let put = roofs.put_in_community(A, &made.id, &roof.id);
        put.await.expect("put in");

        roofs.end_community(A, &made.id).await.expect("ended");
        assert!(network.chat(A, news).is_err());
        let place = roofs.community_of(A, &tiles.id).await.expect("a place");
        assert!(place.community.is_none());
        std::fs::remove_dir_all(root).ok();
    }
}
