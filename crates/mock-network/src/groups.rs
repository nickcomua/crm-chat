//! Who may do what in the mock's groups and channels (`writeRules`,
//! `moderation`): the chat's owner, its admins and what each may do, the
//! people it limits, what its plain members may not send, and slow mode.
//!
//! What A may not write is refused here too, as the real network refuses
//! it, so a page that offered it anyway fails its scenario.
//!
//! | op (`/world/…`) | body | answers |
//! |---|---|---|
//! | `role` | `{chat, user?: "a", role: Role}` | `{}`: the owner makes `user` that (`{"_tag": "Admin", "rights": ["Post"]}`) |
//! | `refused` | `{chat, refused: [MemberRight]}` | `{}`: what plain members may not do from now on |
//! | `slow_mode` | `{chat, seconds}` | `{}` |
//! | `own_group` | `{title, owner?: "b", forum?}` | `{}`: a group of B's with A in it (or of A's with B in it), unless there is one |
//! | `rights` | `{chat}` | `{owner, admins, limited, refused, slow}` |

use std::collections::BTreeMap;

use async_trait::async_trait;
use crm_chat_core::{
    AdminLog, AdminRight, ChatKind, Closed, GroupRules, LiveEvent, MediaKind, MemberRight, Role,
    ServiceEvent, WriteRule,
};
use crm_chat_network::{vocabulary as v, Error, Moderation, Result, WriteRules};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::control::{arg, arg_or, place};
use crate::network::new_chat;
use crate::world::{name_of, ChatData, Content, State, Who, A, B};
use crate::MockNetwork;

/// A chat's rights beside its owner, who may do everything.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Rights {
    pub admins: BTreeMap<String, Vec<AdminRight>>,
    /// The people the chat limits, and what each may not do.
    pub limited: BTreeMap<String, Vec<MemberRight>>,
    pub banned: Vec<String>,
    /// What plain members may not do.
    pub refused: Vec<MemberRight>,
    pub slow: i32,
}

impl ChatData {
    /// Whether `user` may do what `right` says.
    pub(crate) fn may(&self, user: &str, right: AdminRight) -> bool {
        self.owner == user
            || self
                .rights
                .admins
                .get(user)
                .is_some_and(|rights| rights.contains(&right))
    }

    fn runs(&self, user: &str) -> bool {
        self.owner == user || self.rights.admins.contains_key(user)
    }

    /// What `user` may write here at `now`.
    pub(crate) fn rule_for(&self, user: &str, now: i32) -> WriteRule {
        match self.kind {
            ChatKind::Channel if !self.may(user, AdminRight::Post) => WriteRule {
                closed: Some(Closed::AdminsOnly),
                ..WriteRule::default()
            },
            ChatKind::Group if !self.runs(user) => {
                let own = self.rights.limited.get(user).cloned().unwrap_or_default();
                let mut rule = WriteRule::of(&self.rights.refused, &own);
                rule.slow = self.rights.slow;
                rule.next_at = self
                    .messages
                    .iter()
                    .rev()
                    .find(|m| m.from == user && m.scheduled.is_none())
                    .map(|m| i64::from(m.date) + i64::from(rule.slow))
                    .filter(|next| rule.slow > 0 && *next > i64::from(now))
                    .unwrap_or(0);
                rule
            }
            _ => WriteRule::default(),
        }
    }
}

/// An admin's rights where they are not chosen one by one.
const EVERY_RIGHT: [AdminRight; 6] = [
    AdminRight::ChangeInfo,
    AdminRight::DeleteMessages,
    AdminRight::Invite,
    AdminRight::Ban,
    AdminRight::Pin,
    AdminRight::AddAdmins,
];

/// What plain members may be refused where writing is one right.
const WHOLE: [MemberRight; 3] = [
    MemberRight::Text,
    MemberRight::Invite,
    MemberRight::ChangeInfo,
];

/// `b` of `user:b`, as the trait names people.
fn user_of(user: &str) -> &str {
    user.strip_prefix("user:").unwrap_or(user)
}

/// The right a message needs.
fn kind_of(content: &Content) -> MemberRight {
    if content.poll.is_some() {
        return MemberRight::Polls;
    }
    match content.media.as_ref().map(|media| media.kind) {
        None => MemberRight::Text,
        Some(MediaKind::Photo) => MemberRight::Photos,
        Some(MediaKind::Video) => MemberRight::Videos,
        Some(MediaKind::Animation | MediaKind::Sticker) => MemberRight::Stickers,
        Some(MediaKind::Voice) => MemberRight::Voice,
        Some(MediaKind::VideoNote) => MemberRight::RoundVideo,
        Some(MediaKind::Audio) => MemberRight::Music,
        Some(MediaKind::Document) => MemberRight::Files,
    }
}

impl State {
    /// Refuses a message the chat does not take from `who` now.
    pub(crate) fn takes(&self, key: &str, who: Who, content: &Content) -> Result<()> {
        if who.account.is_none() {
            return Ok(());
        }
        let rule = self.chat(key)?.rule_for(who.user, self.now());
        if rule.closed.is_some() || rule.refused.contains(&kind_of(content)) {
            return Err(Error::new("CHAT_WRITE_FORBIDDEN"));
        }
        if rule.next_at > 0 && content.schedule.is_none() {
            let left = rule.next_at - i64::from(self.now());
            return Err(Error::new(format!("SLOWMODE_WAIT_{left}")));
        }
        Ok(())
    }

    /// The chat's rights changed: its row, and the page looks again.
    pub(crate) fn rights_changed(&mut self, key: &str) {
        self.refresh(key);
        self.tell_a(|state, account| {
            let who = Who::device(account);
            let chat = state.world.chats.get(key)?;
            (chat.is_of(who)).then(|| LiveEvent::Rules {
                chat_id: Self::chat_id(who, key, None),
            })
        });
    }

    fn set_role(&mut self, key: &str, user: &str, role: Role) -> Result<()> {
        let chat = self.chat_mut(key)?;
        if chat.owner == user {
            return Err(Error::new("The owner stays the owner"));
        }
        let rights = &mut chat.rights;
        rights.admins.remove(user);
        rights.limited.remove(user);
        rights.banned.retain(|banned| banned != user);
        let user = user.to_owned();
        let stays = match role {
            Role::Owner => return Err(Error::new("A chat has one owner")),
            Role::Admin { rights: may } => {
                rights.admins.insert(user.clone(), may);
                true
            }
            Role::Restricted { refused, .. } => {
                rights.limited.insert(user.clone(), refused);
                true
            }
            Role::Banned { .. } => {
                rights.banned.push(user.clone());
                false
            }
            Role::Member => true,
            Role::Left => false,
        };
        if !stays {
            chat.members.retain(|member| *member != user);
        } else if !chat.members.contains(&user) {
            chat.members.push(user.clone());
            chat.users.entry(user).or_default();
        }
        self.rights_changed(key);
        Ok(())
    }
}

#[async_trait]
impl WriteRules for MockNetwork {
    async fn write_rule(&self, id: &str, chat_id: &str) -> Result<WriteRule> {
        let (key, thread) = self.chat(id, chat_id)?;
        // Readers of a channel comment under its posts.
        if thread.is_some_and(|thread| thread.starts_with('c')) {
            return Ok(WriteRule::default());
        }
        self.read(|state| {
            let chat = state.chat(&key)?;
            let mut rule = chat.rule_for(Who::device(id).user, state.now());
            rule.closed = rule.closed.or(state.closed_for(chat, Who::device(id)));
            Ok(rule)
        })
    }
}

impl MockNetwork {
    /// A changes the chat, which takes `right`.
    fn as_admin(
        &self,
        id: &str,
        chat_id: &str,
        right: AdminRight,
        change: impl FnOnce(&mut State, &str) -> Result<()>,
    ) -> Result<()> {
        let (key, _) = self.chat(id, chat_id)?;
        self.write(|state| {
            if !state.chat(&key)?.may(A, right) {
                return Err(Error::new("CHAT_ADMIN_REQUIRED"));
            }
            change(state, &key)
        })
    }
}

#[async_trait]
impl Moderation for MockNetwork {
    fn rules(&self) -> bool {
        self.has(v::GROUP_RULES)
    }

    /// The mock has no rules of a topic's own: they are its group's, by
    /// whichever id they are named.
    fn rules_of_topics(&self) -> bool {
        self.has(v::TOPIC_RULES)
    }

    fn moderates_groups(&self) -> bool {
        self.has(v::GROUP_MODERATION)
    }

    fn slows(&self) -> bool {
        self.has(v::SLOW_MODE)
    }

    fn refuses_kinds(&self) -> bool {
        self.has(v::KIND_RIGHTS)
    }

    fn limits_members(&self) -> bool {
        self.has(v::LIMIT_MEMBERS)
    }

    fn chooses_rights(&self) -> bool {
        self.has(v::ADMIN_RIGHTS)
    }

    fn tags_members(&self) -> bool {
        self.has(v::MEMBER_TAGS)
    }

    fn logs_admins(&self) -> bool {
        self.has(v::ADMIN_LOG)
    }

    async fn set_role(&self, id: &str, chat_id: &str, user: &str, role: Role) -> Result<()> {
        let limits = matches!(role, Role::Restricted { .. } | Role::Banned { .. });
        if limits && !self.limits_members() {
            return Err(Error::unsupported("limitMembers"));
        }
        let role = match role {
            Role::Admin { .. } if !self.chooses_rights() => Role::Admin {
                rights: EVERY_RIGHT.to_vec(),
            },
            role => role,
        };
        let right = match role {
            Role::Owner | Role::Admin { .. } => AdminRight::AddAdmins,
            _ => AdminRight::Ban,
        };
        let name = name_of(user_of(user));
        let text = match &role {
            Role::Owner | Role::Admin { .. } => format!("made {name} an admin"),
            Role::Member => format!("gave {name} a plain member's rights"),
            Role::Restricted { .. } => format!("restricted {name}"),
            Role::Banned { .. } => format!("banned {name}"),
            Role::Left => format!("removed {name}"),
        };
        self.as_admin(id, chat_id, right, |state, key| {
            let removed = matches!(role, Role::Left | Role::Banned { .. });
            if removed && state.chat(key)?.members.iter().any(|m| m == user_of(user)) {
                let who = vec![crm_chat_core::Sender {
                    id: format!("user:{}", user_of(user)),
                    name: name.into(),
                }];
                state.tell_line(Who::device(id), key, ServiceEvent::Removed { who })?;
            }
            state.set_role(key, user_of(user), role)
        })?;
        self.note_done(id, chat_id, text)
    }

    async fn group_rules(&self, id: &str, chat_id: &str) -> Result<GroupRules> {
        let (key, _) = self.chat(id, chat_id)?;
        self.read(|state| {
            let rights = &state.chat(&key)?.rights;
            Ok(GroupRules {
                refused: rights.refused.clone(),
                slow: rights.slow,
                choices: if self.refuses_kinds() {
                    Vec::new()
                } else {
                    WHOLE.to_vec()
                },
            })
        })
    }

    async fn set_refused(&self, id: &str, chat_id: &str, refused: &[MemberRight]) -> Result<()> {
        let mut refused = refused.to_vec();
        if !self.refuses_kinds() {
            // Writing is allowed or not, as a whole.
            let quiet = refused.contains(&MemberRight::Text);
            refused.retain(|right| WHOLE[1..].contains(right));
            if quiet {
                refused.extend(MemberRight::SENDING);
            }
        }
        self.as_admin(id, chat_id, AdminRight::Ban, |state, key| {
            state.chat_mut(key)?.rights.refused = refused;
            state.rights_changed(key);
            Ok(())
        })?;
        self.note_done(id, chat_id, "changed what members may do".into())
    }

    async fn set_slow_mode(&self, id: &str, chat_id: &str, seconds: i32) -> Result<()> {
        if !self.slows() {
            return Err(Error::unsupported("slowMode"));
        }
        self.as_admin(id, chat_id, AdminRight::Ban, |state, key| {
            state.chat_mut(key)?.rights.slow = seconds.max(0);
            state.rights_changed(key);
            Ok(())
        })?;
        self.note_done(id, chat_id, "changed slow mode".into())
    }

    async fn set_tag(&self, id: &str, chat_id: &str, user: &str, tag: &str) -> Result<()> {
        if !self.tags_members() {
            return Err(Error::unsupported("setTag"));
        }
        self.tag(id, chat_id, user, tag)
    }

    async fn admin_log(&self, id: &str, chat_id: &str, next: Option<&str>) -> Result<AdminLog> {
        if !self.logs_admins() {
            return Err(Error::unsupported("adminLog"));
        }
        self.done_lately(id, chat_id, next)
    }
}

/// The world's operations of the module's table; `None` for any other.
pub(crate) fn world_op(network: &MockNetwork, op: &str, body: &Value) -> Option<Result<Value>> {
    let known = ["role", "refused", "slow_mode", "rights"].contains(&op);
    if op == "own_group" {
        return Some(own_group(network, body));
    }
    known.then(|| change(network, op, body))
}

fn own_group(network: &MockNetwork, body: &Value) -> Result<Value> {
    let title: String = arg(body, "title")?;
    let owner: String = arg_or(body, "owner", B.to_owned())?;
    let forum: bool = arg_or(body, "forum", false)?;
    let other = if owner == A { B } else { A };
    network.write(|state| {
        if state.world.chats.values().any(|chat| chat.title == title) {
            return Ok(json!({}));
        }
        let key = format!("own-{}", title.to_lowercase().replace(' ', "-"));
        let mut chat = new_chat(&key, ChatKind::Group, &title, &owner);
        chat.members.push(other.to_owned());
        chat.users.insert(other.to_owned(), Default::default());
        if forum {
            chat.forum = true;
            chat.topics.insert(1, "General".into());
        }
        state.world.seq += 1;
        chat.last_seq = state.world.seq;
        state.world.chats.insert(key.clone(), chat);
        state.refresh(&key);
        Ok(json!({}))
    })
}

fn change(network: &MockNetwork, op: &str, body: &Value) -> Result<Value> {
    let at = place(body, "chat")?;
    let peer = network.peer_b();
    network.write(|state| {
        let (key, _) = peer.resolve(state, &at)?;
        match op {
            "role" => {
                let user: String = arg_or(body, "user", A.to_owned())?;
                state.set_role(&key, &user, arg(body, "role")?)?;
            }
            "refused" => state.chat_mut(&key)?.rights.refused = arg(body, "refused")?,
            "slow_mode" => state.chat_mut(&key)?.rights.slow = arg(body, "seconds")?,
            _ => {
                let chat = state.chat(&key)?;
                let mut told = json!(chat.rights);
                told["owner"] = json!(chat.owner);
                return Ok(told);
            }
        }
        state.rights_changed(&key);
        Ok(json!({}))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crm_chat_core::{Network, SendOptions};
    use crm_chat_network::Network as _;

    async fn online(name: &str) -> MockNetwork {
        let root = std::env::temp_dir().join(format!(
            "crm-chat-mock-groups-{name}-{}",
            std::process::id()
        ));
        let network = MockNetwork::posing_as(root, Network::Telegram);
        network.reset(&crate::Setup::default());
        network.restore().await.expect("restored");
        network
    }

    async fn chat(network: &MockNetwork, title: &str) -> String {
        let rows = network.chat_previews(A).await.expect("rows");
        let row = rows.into_iter().find(|row| row.title == title);
        row.expect("listed").id
    }

    async fn send(network: &MockNetwork, chat: &str) -> Result<()> {
        network
            .send_message(A, chat, "hello", None, &SendOptions::default())
            .await
            .map(|_| ())
    }

    #[tokio::test]
    async fn only_who_may_post_writes_in_a_channel() {
        let network = online("channel").await;
        let channel = chat(&network, "Test channel").await;
        let rule = network.write_rule(A, &channel).await.expect("rule");
        assert_eq!(rule.closed, Some(Closed::AdminsOnly));
        assert!(send(&network, &channel).await.is_err());
        // Its readers write under its posts all the same.
        let comments = network.write_rule(A, &format!("{channel}~c1")).await;
        assert_eq!(comments.expect("rule").closed, None);
        // An admin who may not post is no writer either.
        for (rights, writes) in [(vec!["Pin"], false), (vec!["Pin", "Post"], true)] {
            let role = json!({ "_tag": "Admin", "rights": rights });
            let body = json!({ "chat": { "channel": "Test channel" }, "role": role });
            change(&network, "role", &body).expect("made");
            let rule = network.write_rule(A, &channel).await.expect("rule");
            assert_eq!(rule.closed.is_none(), writes);
            assert_eq!(send(&network, &channel).await.is_ok(), writes);
        }
    }

    #[tokio::test]
    async fn a_group_may_refuse_kinds_and_slow_its_members() {
        let network = online("group").await;
        let group = chat(&network, "Test group").await;
        let at = json!({ "group": "Test group" });
        let all: Vec<_> = MemberRight::SENDING.to_vec();
        let owner = network.read(|state| {
            let chats = &state.world.chats;
            let chat = chats.values().find(|chat| chat.title == "Test group");
            chat.expect("there").owner.clone()
        });
        assert_ne!(owner, A, "A is a plain member");
        change(&network, "refused", &json!({ "chat": at, "refused": all })).expect("set");
        let rule = network.write_rule(A, &group).await.expect("rule");
        assert_eq!(rule.closed, Some(Closed::AdminsOnly));
        change(
            &network,
            "refused",
            &json!({ "chat": at, "refused": ["Voice"] }),
        )
        .expect("set");
        change(&network, "slow_mode", &json!({ "chat": at, "seconds": 30 })).expect("set");
        let rule = network.write_rule(A, &group).await.expect("rule");
        assert_eq!((rule.closed, rule.slow, rule.next_at), (None, 30, 0));
        assert_eq!(rule.refused, [MemberRight::Voice]);
        send(&network, &group).await.expect("the first goes");
        let rule = network.write_rule(A, &group).await.expect("rule");
        assert!(rule.next_at > 0);
        let error = send(&network, &group).await.expect_err("the second waits");
        assert!(error.text().contains("SLOWMODE_WAIT"));
        // A plain member changes nothing.
        assert!(network.set_slow_mode(A, &group, 0).await.is_err());
    }
}
