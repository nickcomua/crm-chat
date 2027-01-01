//! People on the mock (`people`, `docs/plans/people.md`): finding B, C and
//! a few made-up people, friend requests both ways, following, blocking,
//! and the private chat with anyone. Which of the person's contacts are
//! on the network (`matchContacts`) is in `contacts.rs`.
//!
//! The world keeps [`Relations`] between its users. A and B start as
//! friends; C and the made-up people are strangers to A. A user is named
//! `user:<x>` on the page (as `GroupAdmin::own_user_id` names A), and the
//! bare `<x>` is taken too.
//!
//! A peer (B, C) answers and asks over the control port
//! (`/peer/<b|c>/<op>`):
//!
//! | op | body | answers |
//! |---|---|---|
//! | `relate` | `{action, user?: "a"}` (a `PersonAction`: `add`, `accept`, `decline`, `cancel`, `remove`, `follow`, `unfollow`, `block`, `unblock`) | the person as the peer sees them after |
//! | `person` | `{user?: "a"}` | the person as the peer sees them |
//! | `people_asking` | | those who asked the peer, and those it asked |

use std::collections::BTreeSet;

use async_trait::async_trait;
use crm_chat_core::{
    ChatKind, ChatPreview, GroupMember, MemberPage, MemberRole, Person, PersonAction, Relation,
};
use crm_chat_network::{vocabulary as v, Error, GroupMembers, People, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::world::{keys, name_of, ChatData, State, Who, A, B, C};
use crate::{MockNetwork, MockPeer};

/// Members of a group per page: few, so that the page asks for more.
const MEMBER_PAGE: usize = 50;

/// Someone the network finds: B, C and the made-up people.
pub(crate) struct Someone {
    pub(crate) user: &'static str,
    username: &'static str,
    pub(crate) phone: &'static str,
    bio: &'static str,
}

/// Made-up people only the network knows: none of them is in a chat
/// until A opens one.
const MADE_UP: [(&str, &str); 2] = [("d", "Dana Example"), ("e", "Eli Example")];

pub(crate) const DIRECTORY: [Someone; 5] = [
    Someone {
        user: A,
        username: "a_mock",
        phone: "+1 555 0101",
        bio: "",
    },
    Someone {
        user: B,
        username: "b_mock",
        phone: crate::places::B_PHONE,
        bio: "The other person",
    },
    Someone {
        user: C,
        username: "c_mock",
        phone: crate::places::C_PHONE,
        bio: "A stranger",
    },
    Someone {
        user: "d",
        username: "dana_example",
        phone: "+1 555 0104",
        bio: "Made up for the mock",
    },
    Someone {
        user: "e",
        username: "eli_example",
        phone: "+1 555 0105",
        bio: "Made up for the mock",
    },
];

/// A made-up person's name.
pub fn made_up_name(user: &str) -> Option<&'static str> {
    MADE_UP
        .iter()
        .find(|(known, _)| *known == user)
        .map(|(_, name)| *name)
}

/// Whether the world has this user (bare, as `b`).
pub(crate) fn is_user(user: &str) -> bool {
    someone(user).is_some()
}

/// The bio a user starts with; `State::bio_of` has the one of now.
pub(crate) fn first_bio(user: &str) -> &'static str {
    someone(user).map(|s| s.bio).unwrap_or_default()
}

fn someone(user: &str) -> Option<&'static Someone> {
    DIRECTORY.iter().find(|s| s.user == user)
}

/// The world's user a page id names: `user:b` or `b`.
fn user_of(user: &str) -> Result<&'static str> {
    let bare = user.strip_prefix("user:").unwrap_or(user);
    someone(bare)
        .map(|s| s.user)
        .ok_or_else(|| Error::new(format!("No user {user}")))
}

/// Who is whose friend, who asked whom, follows or blocked whom. Pairs
/// are `(from, to)`; friends are kept both ways round.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Relations {
    friends: BTreeSet<(String, String)>,
    asked: BTreeSet<(String, String)>,
    follows: BTreeSet<(String, String)>,
    blocks: BTreeSet<(String, String)>,
}

fn pair(from: &str, to: &str) -> (String, String) {
    (from.to_owned(), to.to_owned())
}

impl Relations {
    /// A new world's: A and B are friends.
    pub fn seeded() -> Self {
        let mut relations = Self::default();
        relations.befriend(A, B);
        relations
    }

    fn befriend(&mut self, x: &str, y: &str) {
        self.friends.insert(pair(x, y));
        self.friends.insert(pair(y, x));
        self.asked.remove(&pair(x, y));
        self.asked.remove(&pair(y, x));
    }

    /// Whom `user` blocked.
    pub fn blocked_by(&self, user: &str) -> Vec<String> {
        self.blocks
            .iter()
            .filter(|(from, _)| from == user)
            .map(|(_, to)| to.clone())
            .collect()
    }

    /// What `from` is to `to`.
    pub fn relation(&self, from: &str, to: &str) -> Relation {
        if from == to {
            Relation::Me
        } else if self.blocks.contains(&pair(from, to)) {
            Relation::Blocked
        } else if self.friends.contains(&pair(from, to)) {
            Relation::Friend
        } else if self.asked.contains(&pair(from, to)) {
            Relation::Asked
        } else if self.asked.contains(&pair(to, from)) {
            Relation::Asks
        } else if self.follows.contains(&pair(from, to)) {
            Relation::Following
        } else {
            Relation::None
        }
    }

    /// What `from` may do about `to` now, the first foremost.
    pub fn actions(&self, from: &str, to: &str) -> Vec<PersonAction> {
        use PersonAction::*;
        let following = self.follows.contains(&pair(from, to));
        let follow = if following { Unfollow } else { Follow };
        match self.relation(from, to) {
            Relation::Me => Vec::new(),
            Relation::Blocked => vec![Unblock],
            Relation::Friend => vec![Remove, follow, Block],
            Relation::Asked => vec![Cancel, follow, Block],
            Relation::Asks => vec![Accept, Decline, Block],
            Relation::Following | Relation::None => vec![Add, follow, Block],
        }
    }

    /// `from` does `action` about `to`; refuses what
    /// [`actions`](Self::actions) does not offer, as a network would.
    pub fn relate(&mut self, from: &str, to: &str, action: PersonAction) -> Result<()> {
        if !self.actions(from, to).contains(&action) {
            return Err(Error::new(format!(
                "{} cannot {action:?} {} now",
                name_of(from),
                name_of(to)
            )));
        }
        if self.blocks.contains(&pair(to, from))
            && matches!(action, PersonAction::Add | PersonAction::Follow)
        {
            return Err(Error::new(format!(
                "{} does not take requests",
                name_of(to)
            )));
        }
        let (there, back) = (pair(from, to), pair(to, from));
        match action {
            PersonAction::Add if self.asked.contains(&back) => self.befriend(from, to),
            PersonAction::Add => {
                self.asked.insert(there);
            }
            PersonAction::Cancel => {
                self.asked.remove(&there);
            }
            PersonAction::Accept => self.befriend(from, to),
            PersonAction::Decline => {
                self.asked.remove(&back);
            }
            PersonAction::Remove => {
                self.friends.remove(&there);
                self.friends.remove(&back);
            }
            PersonAction::Follow => {
                self.follows.insert(there);
            }
            PersonAction::Unfollow => {
                self.follows.remove(&there);
            }
            PersonAction::Block => {
                self.friends.remove(&there);
                self.friends.remove(&back);
                self.asked.remove(&there);
                self.asked.remove(&back);
                self.follows.remove(&there);
                self.blocks.insert(there);
            }
            PersonAction::Unblock => {
                self.blocks.remove(&there);
            }
        }
        Ok(())
    }

    /// Those who asked `user`, and those `user` asked.
    fn asking(&self, user: &str) -> Vec<String> {
        let mut found: Vec<String> = self
            .asked
            .iter()
            .filter(|(_, to)| to == user)
            .map(|(from, _)| from.clone())
            .collect();
        found.extend(
            self.asked
                .iter()
                .filter(|(from, _)| from == user)
                .map(|(_, to)| to.clone()),
        );
        found
    }
}

/// By how many messages A wrote in the chat with each.
#[async_trait]
impl crm_chat_network::TopPeople for MockNetwork {
    async fn top_people(&self, id: &str) -> Result<Vec<Person>> {
        self.read(|state| {
            Self::signed_in(state, id)?;
            let mut counted: Vec<(usize, String)> = state
                .world
                .chats
                .values()
                .filter(|chat| chat.kind == ChatKind::Dialog)
                .filter_map(|chat| {
                    let other = chat.members.iter().find(|user| *user != A)?;
                    let own = chat.messages.iter().filter(|m| m.from == A).count();
                    (own > 0).then(|| (own, other.clone()))
                })
                .collect();
            counted.sort_by(|x, y| y.cmp(x));
            counted.dedup_by(|x, y| x.1 == y.1);
            let who = Who::device(id);
            Ok(counted
                .iter()
                .take(8)
                .map(|(_, user)| person(state, who, user))
                .collect())
        })
    }
}

/// The private chat of two users, if there is one.
pub(crate) fn dialog_key(state: &State, x: &str, y: &str) -> Option<String> {
    let all: Vec<&ChatData> = state
        .world
        .chats
        .values()
        .filter(|chat| {
            chat.kind == ChatKind::Dialog
                && chat.members.len() == 2
                && chat.members.iter().any(|m| m == x)
                && chat.members.iter().any(|m| m == y)
        })
        .collect();
    // The plain direct chat of A and B before its encrypted one.
    all.iter()
        .find(|chat| chat.key == keys::DIRECT)
        .or_else(|| all.first())
        .map(|chat| chat.key.clone())
}

/// `to` as `who` sees them.
pub(crate) fn person(state: &State, who: Who, to: &str) -> Person {
    let known = someone(to);
    let relations = &state.world.relations;
    let relation = relations.relation(who.user, to);
    let chat_id = dialog_key(state, who.user, to)
        .filter(|key| {
            state
                .world
                .chats
                .get(key)
                .is_some_and(|chat| state.listed(chat, who.user))
        })
        .map(|key| State::chat_id(who, &key, None));
    let mut person = Person {
        user: format!("user:{to}"),
        name: name_of(to).to_owned(),
        username: known.map(|s| s.username.to_owned()).unwrap_or_default(),
        // A number shows to friends only, as most networks keep it.
        phones: known
            .filter(|_| relation == Relation::Friend)
            .map(|s| vec![s.phone.to_owned()])
            .unwrap_or_default(),
        bio: state.bio_of(to),
        link: known
            .map(|s| format!("https://mock.invalid/{}", s.username))
            .unwrap_or_default(),
        relation,
        actions: relations.actions(who.user, to),
        chat_id,
        private: to == C,
        ..Person::default()
    };
    if to == A && who.user != A {
        state.as_others_see(who.user, &mut person);
    } else if to == A {
        let username = &state.world.account_settings.username;
        person.username.clone_from(username);
    }
    person
}

/// Whether a query is A's own username or number, whole: the networks find
/// one's own account by these.
fn asks_for_a(state: &State, query: &str) -> bool {
    let query = query.trim();
    let digits = |text: &str| -> String { text.chars().filter(char::is_ascii_digit).collect() };
    let number = someone(A).map(|a| digits(a.phone)).unwrap_or_default();
    let username = &state.world.account_settings.username;
    (!username.is_empty() && query.trim_start_matches('@').eq_ignore_ascii_case(username))
        || (query.starts_with('+') && digits(query) == number)
}

/// How well `someone` matches a query: lower is better.
fn rank(found: &Someone, query: &str) -> Option<u8> {
    let query = query.trim().trim_start_matches('@').to_lowercase();
    if query.is_empty() {
        return None;
    }
    let name = name_of(found.user).to_lowercase();
    let username = found.username.to_lowercase();
    let digits: String = query.chars().filter(char::is_ascii_digit).collect();
    let phone: String = found.phone.chars().filter(char::is_ascii_digit).collect();
    if name == query || username == query {
        Some(0)
    } else if name.starts_with(&query) || username.starts_with(&query) {
        Some(1)
    } else if name.contains(&query) || username.contains(&query) {
        Some(2)
    } else if digits.len() >= 4 && digits.len() * 2 >= query.len() && phone.contains(&digits) {
        Some(3)
    } else {
        None
    }
}

/// The first member made the group; the rest are ordinary ones.
#[async_trait]
impl GroupMembers for MockNetwork {
    async fn group_members(
        &self,
        id: &str,
        chat_id: &str,
        from: Option<&str>,
    ) -> Result<MemberPage> {
        let (key, _) = self.chat(id, chat_id)?;
        let from: usize = from.and_then(|from| from.parse().ok()).unwrap_or(0);
        self.read(|state| {
            let chat = state.chat(&key)?;
            if chat.kind != ChatKind::Group {
                return Err(Error::new("The mock lists the members of groups only"));
            }
            let members = chat
                .members
                .iter()
                .enumerate()
                .skip(from)
                .take(MEMBER_PAGE)
                .map(|(at, member)| {
                    let mut person = person(state, Who::device(id), member);
                    if member == A {
                        person.relation = Relation::Me;
                    }
                    let role = if at == 0 {
                        MemberRole::Owner
                    } else {
                        MemberRole::Member
                    };
                    GroupMember { person, role }
                })
                .collect();
            let next = from + MEMBER_PAGE;
            Ok(MemberPage {
                members,
                next: (next < chat.members.len()).then(|| next.to_string()),
            })
        })
    }
}

#[async_trait]
impl People for MockNetwork {
    fn blocks(&self) -> bool {
        self.has(v::BLOCKING)
    }

    async fn find_people(&self, id: &str, query: &str) -> Result<Vec<Person>> {
        self.write(|state| {
            Self::signed_in(state, id)?;
            state.refuse("people")?;
            let mut found: Vec<(u8, &Someone)> = DIRECTORY
                .iter()
                .filter(|s| s.user != A)
                // Someone who blocked A is not found.
                .filter(|s| state.world.relations.relation(s.user, A) != Relation::Blocked)
                .filter_map(|s| rank(s, query).map(|r| (r, s)))
                .collect();
            found.sort_by_key(|(r, _)| *r);
            let own = asks_for_a(state, query).then_some(A);
            let others = found.into_iter().map(|(_, s)| s.user);
            Ok(own
                .into_iter()
                .chain(others)
                .map(|user| person(state, Who::device(id), user))
                .collect())
        })
    }

    async fn person(&self, id: &str, user: &str) -> Result<Person> {
        let user = user_of(user)?;
        self.read(|state| {
            Self::signed_in(state, id)?;
            Ok(person(state, Who::device(id), user))
        })
    }

    async fn person_of_chat(&self, id: &str, chat_id: &str) -> Result<Option<Person>> {
        let (key, _) = self.chat(id, chat_id)?;
        self.read(|state| {
            let chat = state.chat(&key)?;
            // Whose notes they are, as Telegram's chat with oneself.
            if chat.kind == ChatKind::Saved {
                return Ok(Some(person(state, Who::device(id), A)));
            }
            if chat.kind != ChatKind::Dialog {
                return Ok(None);
            }
            Ok(chat
                .members
                .iter()
                .find(|m| m.as_str() != A)
                .map(|other| person(state, Who::device(id), other)))
        })
    }

    async fn relate(
        &self,
        id: &str,
        user: &str,
        action: PersonAction,
        _note: &str,
    ) -> Result<Person> {
        let user = user_of(user)?;
        self.write(|state| {
            Self::signed_in(state, id)?;
            state.world.relations.relate(A, user, action)?;
            Ok(person(state, Who::device(id), user))
        })
    }

    async fn people_asking(&self, id: &str) -> Result<Vec<Person>> {
        self.read(|state| {
            Self::signed_in(state, id)?;
            Ok(state
                .world
                .relations
                .asking(A)
                .iter()
                .map(|user| person(state, Who::device(id), user))
                .collect())
        })
    }

    async fn person_chat(&self, id: &str, user: &str) -> Result<ChatPreview> {
        let user = user_of(user)?;
        if user == A {
            return Err(Error::new("A's own chat is Saved Messages"));
        }
        self.write(|state| {
            Self::signed_in(state, id)?;
            let key = match dialog_key(state, A, user) {
                Some(key) => {
                    let chat = state.chat_mut(&key)?;
                    // A deleted chat comes back; a request stays one until
                    // A writes or accepts it.
                    if let Some(member) = chat.users.get_mut(A) {
                        member.hidden = false;
                    }
                    key
                }
                None => {
                    let key = if user == C {
                        keys::STRANGER.to_owned()
                    } else {
                        format!("dm-{user}")
                    };
                    let mut chat = ChatData::new(&key, ChatKind::Dialog, "", &[A, user], A);
                    chat.dialog = Some("plain".into());
                    // Nothing reaches them until A writes.
                    chat.users.entry(user.to_owned()).or_default().hidden = true;
                    state.world.chats.insert(key.clone(), chat);
                    key
                }
            };
            state.world.seq += 1;
            let seq = state.world.seq;
            state.chat_mut(&key)?.last_seq = seq;
            state.refresh(&key);
            Ok(state.preview(state.chat(&key)?, Who::device(id)))
        })
    }
}

fn target(body: &Value) -> Result<&'static str> {
    user_of(body.get("user").and_then(Value::as_str).unwrap_or(A))
}

/// The peer side's operations (see the module's table); `None` for any
/// other.
pub(crate) fn peer_op(peer: &MockPeer, op: &str, body: &Value) -> Option<Result<Value>> {
    let me = peer.user();
    let answer = match op {
        "relate" => (|| {
            let action: PersonAction = serde_json::from_value(
                body.get("action")
                    .cloned()
                    .ok_or_else(|| Error::new("relate needs an action"))?,
            )
            .map_err(|e| Error::new(format!("Not an action: {e}")))?;
            let to = target(body)?;
            peer.network.write(|state| {
                state.world.relations.relate(me, to, action)?;
                Ok(json!(person(state, Who::user(me), to)))
            })
        })(),
        "person" => target(body).map(|to| {
            peer.network
                .read(|state| json!(person(state, Who::user(me), to)))
        }),
        "people_asking" => Ok(peer.network.read(|state| {
            json!(state
                .world
                .relations
                .asking(me)
                .iter()
                .map(|user| person(state, Who::user(me), user))
                .collect::<Vec<_>>())
        })),
        _ => return None,
    };
    Some(answer)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crm_chat_network::{Network, Requests};

    async fn online(name: &str) -> MockNetwork {
        let dir = std::env::temp_dir().join(format!(
            "crm-chat-mock-people-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let network = MockNetwork::new(dir);
        network
            .write(|state| {
                state.world.settings.connect_ms = 0;
                Ok(())
            })
            .expect("fast");
        network.restore().await.expect("restored");
        network
    }

    async fn listed(network: &MockNetwork, chat_id: &str) -> bool {
        network
            .chat_previews(A)
            .await
            .expect("list")
            .iter()
            .any(|p| p.id == chat_id)
    }

    #[tokio::test]
    async fn found_asked_and_accepted_through_the_trait() {
        let network = online("asked").await;
        let own = network.find_people(A, "@a_mock").await.expect("found");
        assert_eq!((own.len(), own[0].relation), (1, Relation::Me));
        let found = network.find_people(A, "c").await.expect("found");
        assert_eq!(found[0].user, "user:c");
        assert_eq!(found[0].relation, Relation::None);
        assert!(found[0].chat_id.is_none());
        let asked = network
            .relate(A, "user:c", PersonAction::Add, "")
            .await
            .expect("asked");
        assert_eq!(asked.relation, Relation::Asked);
        let c = network.third();
        let accepted = peer_op(&c, "relate", &json!({"action": "accept"}))
            .expect("an op")
            .expect("accepted");
        assert_eq!(accepted["relation"], "friend");
        let now = network.person(A, "c").await.expect("person");
        assert_eq!(now.relation, Relation::Friend);
        assert!(network.people_asking(A).await.expect("asking").is_empty());
    }

    #[tokio::test]
    async fn a_chat_with_someone_found_says_nothing_until_written() {
        let network = online("chat").await;
        let chat = network.person_chat(A, "user:d").await.expect("chat");
        assert_eq!(chat.title, "Dana Example");
        assert!(listed(&network, &chat.id).await);
        let seen = network.read(|state| {
            let chat = state.chat("dm-d").expect("made");
            state.listed(chat, "d")
        });
        assert!(!seen, "Dana sees no chat before A writes");
        let again = network.person_chat(A, "d").await.expect("again");
        assert_eq!(again.id, chat.id);
        // The chat with B is the seeded one.
        let b = network.person_chat(A, "user:b").await.expect("b");
        assert_eq!(b.id, "a:b");
        let person = network.person_of_chat(A, "a:b").await.expect("of chat");
        assert_eq!(person.expect("b").relation, Relation::Friend);
    }

    #[tokio::test]
    async fn a_deleted_chat_leaves_the_list_until_its_next_message() {
        let network = online("deleted").await;
        let b = network.peer_b();
        b.send_text(&crate::Place::Direct, "before", false)
            .expect("sent");
        let delete = network.delete_chats().expect("deleteChat");
        delete.delete_chat(A, "a:b", false).await.expect("deleted");
        assert!(!listed(&network, "a:b").await);
        b.send_text(&crate::Place::Direct, "after", false)
            .expect("sent");
        assert!(listed(&network, "a:b").await);
        let messages = network.messages(A, "a:b", None).await.expect("history");
        assert_eq!(
            messages.iter().map(|m| m.text.as_str()).collect::<Vec<_>>(),
            ["after"]
        );
        // Only the owner deletes a group for everyone.
        assert!(delete.delete_chat(A, "a:g", true).await.is_err());
    }

    #[tokio::test]
    async fn a_declined_request_goes_and_comes_back_with_a_new_message() {
        let network = online("declined").await;
        let c = network.third();
        c.send_text(&crate::Place::Direct, "may I", false)
            .expect("sent");
        let requests = network.message_requests(A).await.expect("requests");
        assert_eq!(requests.len(), 1);
        let chat_id = requests[0].id.clone();
        network
            .answer_request(A, &chat_id, false)
            .await
            .expect("declined");
        assert!(network.message_requests(A).await.expect("none").is_empty());
        assert!(!listed(&network, &chat_id).await);
        c.send_text(&crate::Place::Direct, "again", false)
            .expect("sent");
        assert_eq!(network.message_requests(A).await.expect("back").len(), 1);
        network
            .answer_request(A, &chat_id, true)
            .await
            .expect("accepted");
        assert!(listed(&network, &chat_id).await);
    }

    #[test]
    fn a_request_goes_both_ways_and_ends_in_friends() {
        let mut r = Relations::seeded();
        assert_eq!(r.relation(A, B), Relation::Friend);
        assert_eq!(r.relation(A, C), Relation::None);
        r.relate(A, C, PersonAction::Add).expect("asked");
        assert_eq!(r.relation(A, C), Relation::Asked);
        assert_eq!(r.relation(C, A), Relation::Asks);
        assert!(r.relate(A, C, PersonAction::Accept).is_err());
        r.relate(C, A, PersonAction::Accept).expect("accepted");
        assert_eq!(r.relation(A, C), Relation::Friend);
        assert_eq!(r.relation(C, A), Relation::Friend);
        r.relate(A, C, PersonAction::Remove).expect("removed");
        assert_eq!(r.relation(C, A), Relation::None);
    }

    #[test]
    fn declining_and_blocking() {
        let mut r = Relations::seeded();
        r.relate(C, A, PersonAction::Add).expect("asked");
        assert_eq!(r.asking(A), vec![C.to_owned()]);
        r.relate(A, C, PersonAction::Decline).expect("declined");
        assert!(r.asking(A).is_empty());
        r.relate(A, B, PersonAction::Block).expect("blocked");
        assert_eq!(r.relation(A, B), Relation::Blocked);
        assert_eq!(r.actions(A, B), vec![PersonAction::Unblock]);
        assert!(r.relate(B, A, PersonAction::Add).is_err());
        r.relate(A, B, PersonAction::Unblock).expect("unblocked");
        assert_eq!(r.relation(A, B), Relation::None);
    }

    #[test]
    fn found_by_name_username_and_number() {
        let c = someone(C).expect("c");
        assert_eq!(rank(c, "C"), Some(0));
        assert_eq!(rank(c, "@c_mo"), Some(1));
        assert_eq!(rank(c, "555 0103"), Some(3));
        assert_eq!(rank(c, ""), None);
        let dana = someone("d").expect("d");
        assert_eq!(rank(dana, "example"), Some(2));
        assert_eq!(made_up_name("d"), Some("Dana Example"));
    }
}
