//! Looking after the mock's groups, channels, folders and people
//! (`members`, `editChat`, `inviteLinks`, `clearHistory`, `editFolders`,
//! `related`, and what `moderation`, `pinChats` and `forums` got beside
//! them).
//!
//! | op (`/world/…`) | body | answers |
//! |---|---|---|
//! | `ask_to_join` | `{chat, user?: "c", about?}` | `{}`: `user` asks to come in |
//! | `views` | `{chat, text, views}` | `{}`: that many saw the post |
//! | `signs` | `{chat, on}` | `{}`: the channel names who wrote its posts |
//! | `badge` | `{chat, badge?}` | `{}`: `Verified`, `Premium`, `Scam`, `Fake`, none |
//! | `headcount` | `{chat, online}` | `{}`: that many more are online |
//! | `birthday` | `{chat, birthday?}` | `{}`: of the person in a private chat |
//! | `shop` | `{chat, shop?}` | `{}`: the same, a business from now on |
//! | `add_member` | `{chat, user}` | `{}`: the owner adds someone |
//! | `shy` | `{chat, user}` | `{}`: someone nobody may add to it, only invite |
//! | `take_invite` | `{chat, user}` | `{}`: they come in by the invite they were sent |
//! | `come_in` | `{chat, user, link}` | `{}`: they come in by an invite link |
//! | `plans` | `{chat}` | the names of what it plans |
//! | `room` | `{chat}` | `{title, description, username, members, tags, links, asks, log, topics, topicNames, note}` |
//! | `folder_rules` | `{account?}` | `{folders: [{id, …FolderRules}]}`, in their order |

use std::collections::{BTreeMap, BTreeSet};

use async_trait::async_trait;
use crm_chat_core::{
    AdminAction, AdminLog, AdminRight, Badge, Birthday, Card, CardKind, ChatKind, ClearRule,
    EditRule, Folder, FolderRules, InviteLink, JoinAsk, LinkRules, LiveEvent, Member, MemberFilter,
    NamedChat, NamedChats, Network, Role, Roster, Sender, ServiceEvent, Shop, TopicGroup,
    TopicIcon, TopicKind,
};
use crm_chat_network::{
    user_id, ClearHistory, EditChat, EditFolders, Error, InviteLinks, Joining, Members, Related,
    Result,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::control::{arg, arg_or, place};
use crate::manners;
use crate::world::{name_of, ChatData, Content, SessionData, State, Who, A, C};
use crate::MockNetwork;

/// What a chat has beside its rights.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Room {
    pub tags: BTreeMap<String, String>,
    pub links: Vec<InviteLink>,
    pub asks: Vec<Ask>,
    pub log: Vec<Done>,
    pub topics: BTreeMap<i32, TopicKept>,
    /// The groups its topics stand in (`crate::forums`).
    pub groups: Vec<TopicGroup>,
    pub views: BTreeMap<u64, i32>,
    /// Its posts name their writer.
    pub signs: bool,
    /// Members online beside those of the scenarios.
    pub online: i32,
    pub badge: Option<Badge>,
    pub birthday: Option<Birthday>,
    pub shop: Option<Shop>,
    /// Those who let nobody add them, and those sent an invite.
    pub shy: BTreeSet<String>,
    pub invited: BTreeSet<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Ask {
    pub user: String,
    pub about: String,
    pub date: i32,
}

/// What an admin did.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Done {
    pub user: String,
    pub text: String,
    pub date: i32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TopicKept {
    pub emoji: String,
    pub closed: bool,
    pub pinned: bool,
    pub muted: bool,
    /// It was said of the topic itself whether it is muted.
    pub own_mute: bool,
    pub kind: TopicKind,
    /// A group's id.
    pub group: String,
    /// The topic of posts this one is a post in.
    pub parent: Option<i32>,
}

/// Pictures for topics: the id is the custom emoji's.
const ICONS: [(&str, &str); 4] = [("901", "💬"), ("902", "📌"), ("903", "🎉"), ("904", "🛠")];

fn sender(user: &str) -> Sender {
    Sender {
        id: format!("user:{user}"),
        name: name_of(user).into(),
    }
}

fn admin_only() -> Error {
    Error::new("CHAT_ADMIN_REQUIRED")
}

/// A page of `all` from `next`, and where the one after starts.
fn page<T>(all: Vec<T>, next: Option<&str>, size: usize) -> Result<(Vec<T>, Option<String>)> {
    let from: usize = match next {
        None => 0,
        Some(next) => next.parse().map_err(|_| Error::new("No such page"))?,
    };
    let after = from + size;
    let more = (after < all.len()).then(|| after.to_string());
    Ok((all.into_iter().skip(from).take(size).collect(), more))
}

/// An account's folders, as the network says them.
pub(crate) fn folders(session: &SessionData) -> Vec<Folder> {
    let mut ids: Vec<i32> = (1..=session.folders.len() as i32).collect();
    let place = |id: &i32| session.folder_order.iter().position(|known| known == id);
    ids.sort_by_key(|id| place(id).unwrap_or(usize::MAX));
    ids.into_iter()
        .map(|id| Folder {
            id,
            title: session.folders[id as usize - 1].clone(),
            icon: session
                .folder_rules
                .get(&id)
                .map(|rules| rules.icon.clone())
                .filter(|icon| !icon.is_empty())
                .unwrap_or_else(|| "Custom".into()),
        })
        // A deleted one keeps its number.
        .filter(|folder| !folder.title.is_empty())
        .collect()
}

impl ChatData {
    pub(crate) fn role_of(&self, user: &str) -> Role {
        if self.owner == user {
            Role::Owner
        } else if let Some(rights) = self.rights.admins.get(user) {
            Role::Admin {
                rights: rights.clone(),
            }
        } else if self.rights.banned.iter().any(|banned| banned == user) {
            Role::Banned { until: 0 }
        } else if let Some(refused) = self.rights.limited.get(user) {
            Role::Restricted {
                refused: refused.clone(),
                until: 0,
            }
        } else if self.members.iter().any(|member| member == user) {
            Role::Member
        } else {
            Role::Left
        }
    }

    /// The lasting invite link, made when first asked for.
    pub(crate) fn main_link(&mut self, pose: Network) -> String {
        if let Some(link) = self.room.links.iter().find(|link| link.main && !link.ended) {
            return link.link.clone();
        }
        let link = if self.room.links.is_empty() {
            format!("https://{}mock-{}", manners::invites_at(pose), self.key)
        } else {
            self.next_link(pose)
        };
        self.room.links.push(InviteLink {
            link: link.clone(),
            main: true,
            ..InviteLink::default()
        });
        link
    }

    fn next_link(&self, pose: Network) -> String {
        let (at, made) = (manners::invites_at(pose), self.room.links.len());
        format!("https://{at}mock-{}-{made}", self.key)
    }

    /// The link still lets people in.
    pub(crate) fn lets_in(&self, link: &str, now: i32) -> bool {
        self.room
            .links
            .iter()
            .find(|known| known.link == link)
            .is_none_or(|known| {
                !known.ended
                    && (known.expires == 0 || known.expires > i64::from(now))
                    && (known.limit == 0 || known.used < known.limit)
            })
    }
}

impl State {
    /// The key of the chat an invite link is for, by the part from
    /// `mock-` on.
    pub(crate) fn invited_to(&self, invite: &str) -> Option<String> {
        let rest = invite.strip_prefix("mock-")?;
        let link = format!("https://{}{invite}", manners::invites_at(self.pose));
        let key = if self.world.chats.contains_key(rest) {
            rest
        } else {
            let (key, _) = rest.rsplit_once('-')?;
            let chat = self.world.chats.get(key)?;
            chat.room.links.iter().find(|known| known.link == link)?;
            key
        };
        let chat = self.world.chats.get(key)?;
        chat.lets_in(&link, self.now()).then(|| key.to_owned())
    }

    fn done(&mut self, key: &str, user: &str, text: String) -> Result<()> {
        let date = self.now();
        self.chat_mut(key)?.room.log.push(Done {
            user: user.into(),
            text,
            date,
        });
        Ok(())
    }

    /// Whether someone lets others add them to the group.
    pub(crate) fn lets_in(&self, key: &str, user: &str) -> Result<()> {
        if self.chat(key)?.room.shy.contains(user) {
            return Err(Error::new(
                "They choose who may add them to groups. Send them an invite.",
            ));
        }
        Ok(())
    }

    /// Sends someone who could not be added an invite in their chat.
    pub(crate) fn invite(&mut self, account: &str, key: &str, user: &str) -> Result<()> {
        let room = self.chat(key)?;
        if !room.room.shy.contains(user) {
            return Err(Error::new("Add them: they let you"));
        }
        let title = room.title.clone();
        let who = Who::device(account);
        let chat = crate::people::dialog_key(self, who.user, user)
            .ok_or_else(|| Error::new("There is no chat with them"))?;
        let mut content = Content::text(&format!("Group invite: {title}"));
        content.extras.card = Some(Card {
            kind: CardKind::Invite,
            title,
            text: String::new(),
            facts: Vec::new(),
            media: Vec::new(),
            locked: String::new(),
            opens: None,
        });
        self.post(who, &chat, None, content)?;
        self.chat_mut(key)?.room.invited.insert(user.to_owned());
        Ok(())
    }

    pub(crate) fn put_in(&mut self, key: &str, by: Who, user: &str) -> Result<()> {
        let chat = self.chat_mut(key)?;
        if chat.members.iter().any(|member| member == user) {
            return Ok(());
        }
        chat.members.push(user.to_owned());
        chat.users.entry(user.to_owned()).or_default();
        let event = if by.user == user {
            ServiceEvent::Joined
        } else {
            ServiceEvent::Added {
                who: vec![sender(user)],
            }
        };
        self.tell_line(by, key, event)?;
        self.refresh(key);
        self.headcount(key);
        Ok(())
    }

    pub(crate) fn online_in(&self, chat: &ChatData) -> i32 {
        let here = chat.members.iter().filter(|user| self.online(user));
        here.count() as i32 + chat.room.online
    }

    fn headcount(&mut self, key: &str) {
        self.tell_a(|state, account| {
            let who = Who::device(account);
            let chat = state.world.chats.get(key)?;
            chat.is_of(who).then(|| LiveEvent::Headcount {
                chat_id: Self::chat_id(who, key, None),
                online: state.online_in(chat),
                members: Some(chat.members.len() as i32),
            })
        });
    }

    /// Sorts the account's chats into its folders anew and tells of them.
    fn sort_folders(&mut self, account: &str) -> Result<()> {
        let session = self.session(account)?;
        let rules = session.folder_rules.clone();
        let who = Who::device(account);
        let mut changed = Vec::new();
        for (key, chat) in &self.world.chats {
            if !chat.is_of(who) {
                continue;
            }
            let id = Self::chat_id(who, key, None);
            let mut folders = chat.folders.clone();
            folders.retain(|folder| !rules.contains_key(folder));
            folders.extend(
                rules
                    .iter()
                    .filter(|(_, rules)| in_folder(self, chat, &id, rules))
                    .map(|(folder, _)| *folder),
            );
            folders.sort_unstable();
            if folders != chat.folders {
                changed.push((key.clone(), folders));
            }
        }
        for (key, folders) in changed {
            self.chat_mut(&key)?.folders = folders;
            self.refresh(&key);
        }
        self.tell_a(|state, open| {
            (open == account).then(|| LiveEvent::Folders {
                folders: state.session(open).map(folders).unwrap_or_default(),
            })
        });
        Ok(())
    }

    /// A's topic list hears of the topic as `change` leaves it.
    pub(crate) fn topic_changed(
        &mut self,
        key: &str,
        topic: i32,
        change: impl FnOnce(&mut TopicKept),
    ) -> Result<()> {
        let chat = self.chat_mut(key)?;
        if !chat.topics.contains_key(&topic) {
            return Err(Error::new(format!("No topic {topic}")));
        }
        change(chat.room.topics.entry(topic).or_default());
        self.tell_a(|state, account| {
            let who = Who::device(account);
            let chat = state.world.chats.get(key)?;
            let row = MockNetwork::topic(state, account, chat, topic, chat.topics.get(&topic)?);
            Some(LiveEvent::Topic {
                chat_id: Self::chat_id(who, key, None),
                topic_id: topic,
                info: Some(row.info),
                state: Some(crm_chat_core::TopicState {
                    pinned: row.pinned,
                    read_inbox: row.read_inbox,
                    mentions: row.mentions,
                    muted: row.muted,
                    follows_mute: row.follows_mute,
                    uncounted: row.uncounted,
                    unread: Some(row.unread),
                    unread_at_least: row.unread_at_least,
                }),
            })
        });
        Ok(())
    }
}

fn in_folder(state: &State, chat: &ChatData, id: &str, rules: &FolderRules) -> bool {
    let named = |chats: &[String]| chats.iter().any(|known| known == id);
    if named(&rules.chats) {
        return true;
    }
    if named(&rules.without) {
        return false;
    }
    let own = chat.users.get(A).cloned().unwrap_or_default();
    let kind = match chat.kind {
        ChatKind::Dialog => rules.contacts || rules.others,
        ChatKind::Group => rules.groups,
        ChatKind::Channel => rules.channels,
        _ => false,
    };
    kind && !(rules.no_muted && own.muted)
        && !(rules.no_archived && own.archived)
        && !(rules.no_read && state.unread(chat, Who::device(A), None) == 0)
}

impl MockNetwork {
    /// A changes the chat, which takes `right`; `text` is what its log says
    /// A did.
    fn keeping<T>(
        &self,
        id: &str,
        chat_id: &str,
        right: AdminRight,
        text: String,
        change: impl FnOnce(&mut State, &str) -> Result<T>,
    ) -> Result<T> {
        let (key, _) = self.chat(id, chat_id)?;
        self.write(|state| {
            if !state.chat(&key)?.may(A, right) {
                return Err(admin_only());
            }
            let answer = change(state, &key)?;
            if !text.is_empty() {
                state.done(&key, A, text)?;
            }
            Ok(answer)
        })
    }

    pub(crate) fn tag(&self, id: &str, chat_id: &str, user: &str, tag: &str) -> Result<()> {
        let user = user_id(user).to_owned();
        let text = format!("changed the tag of {} to “{tag}”", name_of(&user));
        self.keeping(id, chat_id, AdminRight::Tags, text, |state, key| {
            let tags = &mut state.chat_mut(key)?.room.tags;
            if tag.is_empty() {
                tags.remove(&user);
            } else {
                tags.insert(user, tag.to_owned());
            }
            Ok(())
        })
    }

    pub(crate) fn done_lately(
        &self,
        id: &str,
        chat_id: &str,
        next: Option<&str>,
    ) -> Result<AdminLog> {
        let (key, _) = self.chat(id, chat_id)?;
        self.read(|state| {
            let chat = state.chat(&key)?;
            if matches!(
                chat.role_of(A),
                Role::Member | Role::Restricted { .. } | Role::Left | Role::Banned { .. }
            ) {
                return Err(admin_only());
            }
            let log = chat.room.log.iter().enumerate().rev();
            let actions = log.map(|(at, done)| AdminAction {
                id: at.to_string(),
                date: done.date.into(),
                who: sender(&done.user),
                text: done.text.clone(),
            });
            let (actions, next) = page(actions.collect(), next, 50)?;
            Ok(AdminLog { actions, next })
        })
    }

    /// Notes in the chat's log what A did as an admin.
    pub(crate) fn note_done(&self, id: &str, chat_id: &str, text: String) -> Result<()> {
        let (key, _) = self.chat(id, chat_id)?;
        self.write(|state| state.done(&key, A, text))
    }

    pub(crate) fn pins_in_order(&self, id: &str, chat_ids: &[String]) -> Result<()> {
        let keys = chat_ids.iter().map(|chat| Ok(self.chat(id, chat)?.0));
        let keys: Vec<String> = keys.collect::<Result<_>>()?;
        self.write(|state| {
            // The last pinned is the first.
            for key in keys.iter().rev() {
                if !state.chat(key)?.users.get(A).is_some_and(|m| m.pinned) {
                    return Err(Error::new("PINNED_DIALOGS_INVALID"));
                }
                state.set_member(A, key, |m, seq| m.pin_seq = seq)?;
            }
            Ok(())
        })
    }

    pub(crate) fn icons() -> Vec<TopicIcon> {
        let icon = |(id, emoji): (&str, &str)| TopicIcon {
            id: id.into(),
            emoji: emoji.into(),
        };
        ICONS.into_iter().map(icon).collect()
    }

    pub(crate) fn change_topic(
        &self,
        id: &str,
        chat_id: &str,
        topic: i32,
        change: impl FnOnce(&mut TopicKept),
    ) -> Result<()> {
        let (key, _) = self.chat(id, chat_id)?;
        self.write(|state| {
            if !state.chat(&key)?.may(A, AdminRight::Topics) {
                return Err(admin_only());
            }
            state.topic_changed(&key, topic, change)
        })
    }

    /// Muting is this account's own affair.
    pub(crate) fn mute_topic(
        &self,
        id: &str,
        chat_id: &str,
        topic: i32,
        muted: bool,
    ) -> Result<()> {
        let (key, _) = self.chat(id, chat_id)?;
        self.write(|state| {
            state.topic_changed(&key, topic, |kept| {
                kept.muted = muted;
                kept.own_mute = true;
            })
        })
    }

    pub(crate) fn name_topic(
        &self,
        id: &str,
        chat_id: &str,
        topic: i32,
        name: &str,
        icon: Option<&str>,
    ) -> Result<()> {
        if name.trim().is_empty() {
            return Err(Error::new("TOPIC_TITLE_EMPTY"));
        }
        let (key, _) = self.chat(id, chat_id)?;
        self.write(|state| {
            let chat = state.chat_mut(&key)?;
            if !chat.may(A, AdminRight::Topics) {
                return Err(admin_only());
            }
            if let Some(known) = chat.topics.get_mut(&topic) {
                *known = name.trim().to_owned();
            }
            state.topic_changed(&key, topic, |kept| {
                if let Some(icon) = icon {
                    kept.emoji = icon.to_owned();
                }
            })
        })
    }
}

#[async_trait]
impl Members for MockNetwork {
    async fn members(
        &self,
        id: &str,
        chat_id: &str,
        filter: MemberFilter,
        query: &str,
        next: Option<&str>,
    ) -> Result<Roster> {
        let (key, _) = self.chat(id, chat_id)?;
        let query = query.trim().to_lowercase();
        self.read(|state| {
            let chat = state.chat(&key)?;
            let people = if filter == MemberFilter::Banned {
                &chat.rights.banned
            } else {
                &chat.members
            };
            let mut members: Vec<Member> = people
                .iter()
                .filter(|user| name_of(user).to_lowercase().starts_with(&query))
                .map(|user| Member {
                    user: sender(user),
                    role: chat.role_of(user),
                    tag: chat.room.tags.get(user).cloned().unwrap_or_default(),
                    online: state.online(user),
                    photo: None,
                    mini: None,
                    own: user == A,
                })
                .filter(|member| match filter {
                    MemberFilter::Admins => {
                        matches!(member.role, Role::Owner | Role::Admin { .. })
                    }
                    MemberFilter::Restricted => matches!(member.role, Role::Restricted { .. }),
                    MemberFilter::All | MemberFilter::Banned => true,
                })
                .collect();
            members.sort_by_key(|member| match member.role {
                Role::Owner => 0,
                Role::Admin { .. } => 1,
                _ => 2,
            });
            let total = members.len() as i32;
            let (members, next) = page(members, next, 50)?;
            Ok(Roster {
                members,
                total,
                next,
            })
        })
    }

    async fn own_role(&self, id: &str, chat_id: &str) -> Result<Role> {
        let (key, _) = self.chat(id, chat_id)?;
        self.read(|state| Ok(state.chat(&key)?.role_of(A)))
    }
}

#[async_trait]
impl EditChat for MockNetwork {
    async fn edit_rule(&self, id: &str, chat_id: &str) -> Result<EditRule> {
        let (key, _) = self.chat(id, chat_id)?;
        // A network that tells no chat's profile (Discord) has only its name.
        let profile = self.has(crm_chat_network::vocabulary::PROFILE);
        self.read(|state| {
            let chat = state.chat(&key)?;
            let room = matches!(chat.kind, ChatKind::Group | ChatKind::Channel);
            let may = room && chat.may(A, AdminRight::ChangeInfo);
            Ok(EditRule {
                title: may,
                description: may && profile,
                public_name: may && profile && chat.owner == A,
                photo: may,
            })
        })
    }

    async fn set_title(&self, id: &str, chat_id: &str, title: &str) -> Result<()> {
        let title = title.trim().to_owned();
        if title.is_empty() {
            return Err(Error::new("CHAT_TITLE_EMPTY"));
        }
        let text = format!("changed the name to “{title}”");
        self.keeping(id, chat_id, AdminRight::ChangeInfo, text, |state, key| {
            state.chat_mut(key)?.title.clone_from(&title);
            state.tell_line(Who::device(id), key, ServiceEvent::Renamed { title })?;
            state.refresh(key);
            Ok(())
        })
    }
}

impl MockNetwork {
    /// Whether a chat has a link that stays, made anew when it is ended.
    fn has_lasting_link(&self) -> bool {
        !self.many_links() || self.changes_links()
    }
}

fn ruled(link: &mut InviteLink, rules: &LinkRules) -> Result<()> {
    if rules.asks && rules.limit > 0 {
        return Err(Error::new("USAGE_LIMIT_INVALID"));
    }
    link.name.clone_from(&rules.name);
    link.expires = rules.expires;
    link.limit = rules.limit;
    link.asks = rules.asks;
    Ok(())
}

#[async_trait]
impl InviteLinks for MockNetwork {
    async fn invite_links(&self, id: &str, chat_id: &str) -> Result<Vec<InviteLink>> {
        let none = String::new();
        let lasting = self.has_lasting_link();
        self.keeping(id, chat_id, AdminRight::Invite, none, |state, key| {
            let pose = state.pose;
            let chat = state.chat_mut(key)?;
            if lasting {
                chat.main_link(pose);
            }
            let asking = chat.room.asks.len() as i32;
            let mut links = chat.room.links.clone();
            for link in links.iter_mut().filter(|link| link.asks && !link.ended) {
                link.waiting = asking;
            }
            links.sort_by_key(|link| (link.ended, !link.main));
            Ok(links)
        })
    }

    fn many_links(&self) -> bool {
        self.has(crm_chat_network::vocabulary::MANY_LINKS)
    }

    fn changes_links(&self) -> bool {
        self.has(crm_chat_network::vocabulary::CHANGE_LINKS)
    }

    async fn make_link(&self, id: &str, chat_id: &str, rules: &LinkRules) -> Result<InviteLink> {
        if !self.many_links() {
            // The one there is, by the new rule.
            let main = self.invite_link(id, chat_id).await?;
            return self.change_link(id, chat_id, &main, rules).await;
        }
        let lasting = self.has_lasting_link();
        if !lasting && (rules.asks || !rules.name.is_empty()) {
            return Err(Error::unsupported("changeLinks"));
        }
        let text = "made an invite".to_owned();
        self.keeping(id, chat_id, AdminRight::Invite, text, |state, key| {
            let pose = state.pose;
            let chat = state.chat_mut(key)?;
            if lasting {
                chat.main_link(pose);
            }
            let mut link = InviteLink {
                link: chat.next_link(pose),
                ..InviteLink::default()
            };
            ruled(&mut link, rules)?;
            chat.room.links.push(link.clone());
            Ok(link)
        })
    }

    async fn change_link(
        &self,
        id: &str,
        chat_id: &str,
        link: &str,
        rules: &LinkRules,
    ) -> Result<InviteLink> {
        let text = "changed an invite link".to_owned();
        let one = !self.many_links();
        if one && (rules.expires != 0 || rules.limit != 0) {
            return Err(Error::unsupported("manyLinks"));
        }
        self.keeping(id, chat_id, AdminRight::Invite, text, |state, key| {
            let links = &mut state.chat_mut(key)?.room.links;
            let known = links.iter_mut().find(|known| known.link == link);
            let known = known.filter(|known| (one || !known.main) && !known.ended);
            let known = known.ok_or_else(|| Error::new("INVITE_HASH_INVALID"))?;
            if one {
                known.asks = rules.asks;
            } else {
                ruled(known, rules)?;
            }
            Ok(known.clone())
        })
    }

    async fn end_link(&self, id: &str, chat_id: &str, link: &str) -> Result<()> {
        let text = "ended an invite link".to_owned();
        let lasting = self.has_lasting_link();
        self.keeping(id, chat_id, AdminRight::Invite, text, |state, key| {
            let pose = state.pose;
            let chat = state.chat_mut(key)?;
            if lasting {
                chat.main_link(pose);
            }
            let known = chat.room.links.iter_mut().find(|known| known.link == link);
            known
                .ok_or_else(|| Error::new("INVITE_HASH_INVALID"))?
                .ended = true;
            if lasting {
                chat.main_link(pose);
            }
            Ok(())
        })
    }

    async fn join_asks(&self, id: &str, chat_id: &str) -> Result<Vec<JoinAsk>> {
        let none = String::new();
        self.keeping(id, chat_id, AdminRight::Invite, none, |state, key| {
            let asks = state.chat(key)?.room.asks.iter();
            Ok(asks
                .map(|ask| JoinAsk {
                    user: sender(&ask.user),
                    about: ask.about.clone(),
                    date: ask.date.into(),
                })
                .collect())
        })
    }

    async fn answer_ask(&self, id: &str, chat_id: &str, user: &str, accept: bool) -> Result<()> {
        let user = user_id(user).to_owned();
        let did = if accept { "let in" } else { "turned down" };
        let text = format!("{did} {}", name_of(&user));
        self.keeping(id, chat_id, AdminRight::Invite, text, |state, key| {
            let asks = &mut state.chat_mut(key)?.room.asks;
            let known = asks.iter().position(|ask| ask.user == user);
            asks.remove(known.ok_or_else(|| Error::new("HIDE_REQUESTER_MISSING"))?);
            if accept {
                state.put_in(key, Who::user(&user), &user)?;
            }
            Ok(())
        })
    }
}

#[async_trait]
impl ClearHistory for MockNetwork {
    async fn clear_rule(&self, id: &str, chat_id: &str) -> Result<ClearRule> {
        let (key, _) = self.chat(id, chat_id)?;
        self.read(|state| {
            let chat = state.chat(&key)?;
            // As Telegram: days in private chats, everyone's in one's own
            // chat, and a channel's readers cannot clear it.
            let dialog = chat.kind == ChatKind::Dialog;
            let owner = chat.owner == A;
            let all = self.for_everyone();
            Ok(ClearRule {
                own: chat.kind != ChatKind::Channel,
                everyone: all && (dialog || (owner && chat.kind != ChatKind::Saved)),
                days: all && (dialog || chat.kind == ChatKind::Saved),
                days_everyone: all && dialog,
            })
        })
    }

    fn for_everyone(&self) -> bool {
        self.has(crm_chat_network::vocabulary::CLEAR_FOR_ALL)
    }

    async fn clear_history(
        &self,
        id: &str,
        chat_id: &str,
        from: i64,
        to: i64,
        everyone: bool,
    ) -> Result<()> {
        let rule = self.clear_rule(id, chat_id).await?;
        let days = from != 0 || to != 0;
        if (everyone && !rule.everyone) || (!everyone && !rule.own) || (days && !rule.days) {
            return Err(admin_only());
        }
        let (key, _) = self.chat(id, chat_id)?;
        self.write(|state| {
            let within = |date: i64| !days || (from..=to).contains(&date);
            let gone: Vec<u64> = state
                .chat(&key)?
                .messages
                .iter()
                .filter(|m| !m.deleted && within(m.date.into()))
                .map(|m| m.id)
                .collect();
            let who = Who::device(id);
            // What another wrote in one's own group goes for all.
            let theirs = state.chat(&key)?.kind != ChatKind::Dialog && everyone;
            if theirs {
                let chat = state.chat_mut(&key)?;
                chat.messages.retain(|m| !gone.contains(&m.id));
            } else {
                state.delete(who, &key, &gone, everyone)?;
            }
            // `delete` tells the other devices, as a page takes off itself the
            // messages it picked. Which ones a cleared chat had, it is told.
            state.tell_a(|_, account| {
                (theirs || account == id).then(|| LiveEvent::Deleted {
                    chat_id: State::chat_id(Who::device(account), &key, None),
                    message_ids: gone.iter().map(ToString::to_string).collect(),
                    kept: Vec::new(),
                    expired: Vec::new(),
                })
            });
            state.refresh(&key);
            Ok(())
        })
    }
}

#[async_trait]
impl EditFolders for MockNetwork {
    fn takes_kinds(&self) -> bool {
        self.has(crm_chat_network::vocabulary::FOLDER_KINDS)
    }

    fn shares(&self) -> bool {
        self.has(crm_chat_network::vocabulary::SHARE_FOLDERS)
    }

    async fn folder_rules(&self, id: &str, folder: i32) -> Result<FolderRules> {
        self.read(|state| {
            let session = state.session(id)?;
            let known = folders(session)
                .into_iter()
                .find(|known| known.id == folder);
            let known = known.ok_or_else(|| Error::new("FILTER_ID_INVALID"))?;
            Ok(session
                .folder_rules
                .get(&folder)
                .cloned()
                .unwrap_or_else(|| {
                    let who = Who::device(id);
                    let chats = state.world.chats.iter();
                    FolderRules {
                        title: known.title,
                        icon: known.icon,
                        chats: chats
                            .filter(|(_, chat)| chat.is_of(who) && chat.folders.contains(&folder))
                            .map(|(key, _)| State::chat_id(who, key, None))
                            .collect(),
                        ..FolderRules::default()
                    }
                }))
        })
    }

    async fn save_folder(&self, id: &str, folder: Option<i32>, rules: &FolderRules) -> Result<i32> {
        let title = rules.title.trim().to_owned();
        if title.is_empty() {
            return Err(Error::new("FILTER_TITLE_EMPTY"));
        }
        let kinds = rules.contacts || rules.others || rules.groups || rules.channels || rules.bots;
        if kinds && !self.has(crm_chat_network::vocabulary::FOLDER_KINDS) {
            return Err(Error::new("A folder has chosen chats here, not kinds"));
        }
        if rules.chats.is_empty() && !kinds {
            return Err(Error::new("FILTER_INCLUDE_EMPTY"));
        }
        self.write(|state| {
            let session = state.session_mut(id)?;
            let folder = match folder {
                Some(folder) => {
                    let known = session.folders.get_mut((folder - 1).max(0) as usize);
                    *known.ok_or_else(|| Error::new("FILTER_ID_INVALID"))? = title.clone();
                    folder
                }
                None => {
                    session.folders.push(title.clone());
                    session.folders.len() as i32
                }
            };
            let rules = FolderRules {
                title,
                ..rules.clone()
            };
            session.folder_rules.insert(folder, rules);
            state.sort_folders(id)?;
            Ok(folder)
        })
    }

    async fn delete_folder(&self, id: &str, folder: i32) -> Result<()> {
        self.write(|state| {
            let session = state.session_mut(id)?;
            let known = session.folders.get_mut((folder - 1).max(0) as usize);
            known
                .ok_or_else(|| Error::new("FILTER_ID_INVALID"))?
                .clear();
            // With no chat and no kind it holds nothing.
            session.folder_rules.insert(folder, FolderRules::default());
            state.sort_folders(id)
        })
    }

    async fn order_folders(&self, id: &str, folders: &[i32]) -> Result<()> {
        self.write(|state| {
            state.session_mut(id)?.folder_order = folders.to_vec();
            state.sort_folders(id)
        })
    }

    async fn folder_link(&self, id: &str, folder: i32) -> Result<String> {
        let rules = self.folder_rules(id, folder).await?;
        // As Telegram: a shared folder has chats, not kinds.
        if rules.chats.is_empty() {
            return Err(Error::new("Only a folder of chosen chats can be shared"));
        }
        Ok(format!("https://t.me/addlist/mock-{folder}"))
    }
}

#[async_trait]
impl Related for MockNetwork {
    async fn common_groups(
        &self,
        id: &str,
        chat_id: &str,
        next: Option<&str>,
    ) -> Result<NamedChats> {
        let (key, _) = self.chat(id, chat_id)?;
        self.read(|state| {
            let other = other_in(state.chat(&key)?)?;
            let chats = common(state, id, &other);
            let total = chats.len() as i32;
            let (chats, next) = page(chats, next, 50)?;
            Ok(NamedChats { chats, total, next })
        })
    }

    async fn similar_channels(&self, id: &str, chat_id: &str) -> Result<NamedChats> {
        let (key, _) = self.chat(id, chat_id)?;
        self.read(|state| {
            let who = Who::device(id);
            let chats = state.world.chats.values().filter(|chat| {
                chat.kind == ChatKind::Channel && chat.key != key && !chat.username.is_empty()
            });
            let chats: Vec<_> = chats.map(|chat| named(who, chat)).collect();
            Ok(NamedChats {
                total: chats.len() as i32,
                chats,
                next: None,
            })
        })
    }
}

/// The other person of a private chat.
fn other_in(chat: &ChatData) -> Result<String> {
    let other = chat.members.iter().find(|user| *user != A);
    other
        .filter(|_| chat.kind == ChatKind::Dialog)
        .cloned()
        .ok_or_else(|| Error::new("Not a private chat"))
}

fn named(who: Who, chat: &ChatData) -> NamedChat {
    NamedChat {
        id: State::chat_id(who, &chat.key, None),
        title: chat.title.clone(),
        kind: chat.kind,
        members: chat.members.len() as i32,
        photo: chat.photo,
        mini: chat.mini.clone(),
    }
}

fn common(state: &State, account: &str, other: &str) -> Vec<NamedChat> {
    let who = Who::device(account);
    let both = |chat: &&ChatData| {
        let has = |user: &str| chat.members.iter().any(|member| member == user);
        chat.kind == ChatKind::Group && chat.is_of(who) && has(A) && has(other)
    };
    let groups = state.world.chats.values().filter(both);
    groups.map(|chat| named(who, chat)).collect()
}

/// How many groups A and the other of a private chat share.
pub(crate) fn common_count(state: &State, account: &str, chat: &ChatData) -> i32 {
    other_in(chat).map_or(0, |other| common(state, account, &other).len() as i32)
}

/// The world's operations of the module's table; `None` for any other.
pub(crate) fn world_op(network: &MockNetwork, op: &str, body: &Value) -> Option<Result<Value>> {
    if op == "folder_rules" {
        return Some(all_folders(network, body));
    }
    let known = [
        "ask_to_join",
        "plans",
        "shy",
        "take_invite",
        "come_in",
        "views",
        "signs",
        "badge",
        "headcount",
        "birthday",
        "shop",
        "add_member",
        "room",
    ];
    known.contains(&op).then(|| change(network, op, body))
}

fn all_folders(network: &MockNetwork, body: &Value) -> Result<Value> {
    let account: String = arg_or(body, "account", A.to_owned())?;
    network.read(|state| {
        let session = state.session(&account)?;
        let rows = folders(session).into_iter().map(|folder| {
            let mut row = json!(session
                .folder_rules
                .get(&folder.id)
                .cloned()
                .unwrap_or_default());
            row["id"] = json!(folder.id);
            row["title"] = json!(folder.title);
            row
        });
        Ok(json!({ "folders": rows.collect::<Vec<_>>() }))
    })
}

fn change(network: &MockNetwork, op: &str, body: &Value) -> Result<Value> {
    let at = place(body, "chat")?;
    let peer = network.peer_b();
    network.write(|state| {
        // One who asks to come in is not in it: by its title first.
        let title = |kind: &str| body["chat"][kind].as_str();
        let title = title("group").or_else(|| title("channel"));
        let mut chats = state.world.chats.values();
        let key = match chats.find(|chat| Some(chat.title.as_str()) == title) {
            Some(chat) => chat.key.clone(),
            None => peer.resolve(state, &at)?.0,
        };
        let now = state.now();
        match op {
            "plans" => {
                let plans = state.plans(&key)?.iter();
                return Ok(json!(plans.map(|plan| &plan.title).collect::<Vec<_>>()));
            }
            "shy" => {
                let user: String = arg(body, "user")?;
                state.chat_mut(&key)?.room.shy.insert(user);
            }
            "take_invite" => {
                let user: String = arg(body, "user")?;
                if !state.chat_mut(&key)?.room.invited.remove(&user) {
                    return Err(Error::new("They were sent no invite"));
                }
                state.put_in(&key, Who::user(&user), &user)?;
            }
            "come_in" => {
                let (user, link): (String, String) = (arg(body, "user")?, arg(body, "link")?);
                let links = &mut state.chat_mut(&key)?.room.links;
                let known = links.iter_mut().find(|known| known.link == link);
                let Some(known) = known.filter(|known| !known.ended) else {
                    return Err(Error::new("The link lets nobody in"));
                };
                known.used += 1;
                state.put_in(&key, Who::user(&user), &user)?;
            }
            "ask_to_join" => {
                let ask = Ask {
                    user: arg_or(body, "user", C.to_owned())?,
                    about: arg_or(body, "about", String::new())?,
                    date: now,
                };
                state.chat_mut(&key)?.room.asks.push(ask);
            }
            "views" => {
                let text: String = arg(body, "text")?;
                let views: i32 = arg(body, "views")?;
                let chat = state.chat_mut(&key)?;
                let post = chat.messages.iter().rev().find(|m| m.text == text);
                let post = post
                    .ok_or_else(|| Error::new(format!("No post {text}")))?
                    .id;
                chat.room.views.insert(post, views);
                state.tell_a(|_, account| {
                    Some(LiveEvent::Views {
                        chat_id: State::chat_id(Who::device(account), &key, None),
                        message_id: post.to_string(),
                        views,
                    })
                });
            }
            "signs" => state.chat_mut(&key)?.room.signs = arg(body, "on")?,
            "badge" => {
                state.chat_mut(&key)?.room.badge = arg_or(body, "badge", None)?;
                state.refresh(&key);
            }
            "headcount" => {
                state.chat_mut(&key)?.room.online = arg(body, "online")?;
                state.headcount(&key);
            }
            "birthday" => state.chat_mut(&key)?.room.birthday = arg_or(body, "birthday", None)?,
            "shop" => state.chat_mut(&key)?.room.shop = arg_or(body, "shop", None)?,
            "add_member" => {
                let user: String = arg(body, "user")?;
                let owner = state.chat(&key)?.owner.clone();
                state.put_in(&key, Who::user(&owner), &user)?;
            }
            _ => {
                let chat = state.chat(&key)?;
                return Ok(json!({
                    "title": chat.title,
                    "description": chat.description,
                    "username": chat.username,
                    "members": chat.members,
                    "tags": chat.room.tags,
                    "links": chat.room.links,
                    "asks": chat.room.asks,
                    "log": chat.room.log,
                    "topics": chat.room.topics,
                    "topicNames": chat.topics,
                }));
            }
        }
        Ok(json!({}))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crm_chat_core::SendOptions;
    use crm_chat_network::{Forums, Joining, Moderation, Network as _, PinChats, Profiles};

    async fn online(name: &str) -> MockNetwork {
        let root =
            std::env::temp_dir().join(format!("crm-chat-mock-rooms-{name}-{}", std::process::id()));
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

    /// A group of A's own.
    async fn own(network: &MockNetwork) -> String {
        let made = network.create_chat(A, "Makers", "", false).await;
        made.expect("made").id
    }

    #[tokio::test]
    async fn members_are_listed_with_what_they_are() {
        let network = online("members").await;
        let group = own(&network).await;
        network.add_member(A, &group, "user:b").await.expect("in");
        network.set_tag(A, &group, "b", "cook").await.expect("tag");
        let all = MemberFilter::All;
        let page = network.members(A, &group, all, "", None).await;
        let page = page.expect("members");
        assert_eq!((page.total, page.members.len(), page.next), (2, 2, None));
        assert_eq!(page.members[0].role, Role::Owner);
        assert!(page.members[0].own);
        assert_eq!(page.members[1].tag, "cook");
        let found = network.members(A, &group, all, "b", None).await;
        assert_eq!(found.expect("found").total, 1);
        let admins = MemberFilter::Admins;
        let page = network.members(A, &group, admins, "", None).await;
        assert_eq!(page.expect("admins").total, 1);
        network
            .set_role(A, &group, "b", Role::Banned { until: 0 })
            .await
            .expect("banned");
        let banned = MemberFilter::Banned;
        let page = network.members(A, &group, banned, "", None).await;
        assert_eq!(page.expect("banned").total, 1);
        let log = network.admin_log(A, &group, None).await.expect("log");
        assert_eq!(log.actions[0].text, "banned B");
    }

    #[tokio::test]
    async fn who_lets_nobody_add_them_comes_by_an_invite() {
        let network = online("shy").await;
        let group = own(&network).await;
        let at = json!({"chat": {"group": "Makers"}, "user": "b"});
        assert!(network.invite_member(A, &group, "user:b").await.is_err());
        change(&network, "shy", &at).expect("shy");
        assert!(network.add_member(A, &group, "user:b").await.is_err());
        assert!(change(&network, "take_invite", &at).is_err());
        network
            .invite_member(A, &group, "user:b")
            .await
            .expect("sent");
        change(&network, "take_invite", &at).expect("in");
        let all = MemberFilter::All;
        let page = network.members(A, &group, all, "", None).await;
        assert_eq!(page.expect("members").total, 2);
    }

    #[tokio::test]
    async fn links_let_in_until_they_end_and_asks_are_answered() {
        let network = online("links").await;
        let group = own(&network).await;
        let main = network.invite_link(A, &group).await.expect("main");
        let rules = LinkRules {
            name: "Friends".into(),
            asks: true,
            ..LinkRules::default()
        };
        let made = network.make_link(A, &group, &rules).await.expect("made");
        assert_ne!(made.link, main);
        let invite = made.link.strip_prefix("https://t.me/+").expect("ours");
        assert!(network.read(|state| state.invited_to(invite).is_some()));
        network
            .end_link(A, &group, &made.link)
            .await
            .expect("ended");
        assert!(network.read(|state| state.invited_to(invite).is_none()));
        // Ending the lasting one makes another.
        network.end_link(A, &group, &main).await.expect("ended");
        let links = network.invite_links(A, &group).await.expect("links");
        assert_eq!(links.iter().filter(|link| !link.ended).count(), 1);
        assert_ne!(links[0].link, main);
        let at = json!({ "chat": { "group": "Makers" }, "about": "let me in" });
        change(&network, "ask_to_join", &at).expect("asked");
        let asks = network.join_asks(A, &group).await.expect("asks");
        assert_eq!(asks[0].about, "let me in");
        let asker = &asks[0].user.id;
        network
            .answer_ask(A, &group, asker, true)
            .await
            .expect("answered");
        let role = network.read(|state| {
            let chats = &state.world.chats;
            let chat = chats.values().find(|chat| chat.title == "Makers");
            chat.expect("there").role_of(C)
        });
        assert_eq!(role, Role::Member);
    }

    #[tokio::test]
    async fn a_plain_member_changes_nothing() {
        let network = online("plain").await;
        let group = chat(&network, "Test group").await;
        let rule = network.edit_rule(A, &group).await.expect("rule");
        assert_eq!(rule, EditRule::default());
        assert!(network.set_title(A, &group, "Mine").await.is_err());
        assert!(network.invite_links(A, &group).await.is_err());
        assert!(network.admin_log(A, &group, None).await.is_err());
        let gone = network.clear_history(A, &group, 0, 0, true).await;
        assert!(gone.is_err());
    }

    #[tokio::test]
    async fn folders_hold_chats_and_kinds() {
        let network = online("folders").await;
        let group = chat(&network, "Test group").await;
        let rules = FolderRules {
            title: "Work".into(),
            channels: true,
            chats: vec![group.clone()],
            ..FolderRules::default()
        };
        let work = network.save_folder(A, None, &rules).await.expect("made");
        let other = FolderRules {
            title: "Groups".into(),
            groups: true,
            without: vec![group.clone()],
            ..FolderRules::default()
        };
        let groups = network.save_folder(A, None, &other).await.expect("made");
        let rows = network.chat_previews(A).await.expect("rows");
        for row in &rows {
            let inside = row.id == group || row.kind == ChatKind::Channel;
            assert_eq!(row.folders.contains(&work), inside, "{}", row.title);
        }
        let row = rows.iter().find(|row| row.id == group).expect("listed");
        assert!(!row.folders.contains(&groups));
        network
            .order_folders(A, &[groups, work])
            .await
            .expect("ordered");
        network.delete_folder(A, work).await.expect("gone");
        let left = network.read(|state| folders(state.session(A).expect("A")));
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].id, groups);
        // Nothing in it is no folder.
        let empty = FolderRules {
            title: "Empty".into(),
            ..FolderRules::default()
        };
        assert!(network.save_folder(A, None, &empty).await.is_err());
        assert!(network.folder_link(A, groups).await.is_err());
    }

    #[tokio::test]
    async fn history_goes_by_days_or_whole() {
        let network = online("clear").await;
        let direct = network.read(|_| {
            let who = Who::device(A);
            State::chat_id(who, crate::world::keys::DIRECT, None)
        });
        for text in ["one", "two"] {
            network
                .send_message(A, &direct, text, None, &SendOptions::default())
                .await
                .expect("sent");
        }
        assert!(network.clear_rule(A, &direct).await.expect("rule").days);
        let kept = |network: &MockNetwork| {
            network.read(|state| {
                let chat = state.chat(crate::world::keys::DIRECT).expect("there");
                let shown = chat
                    .messages
                    .iter()
                    .filter(|m| state.visible(chat, m, Who::device(A), None) && !m.deleted);
                shown.count()
            })
        };
        let before = kept(&network);
        network
            .clear_history(A, &direct, 1, 2, false)
            .await
            .expect("no such day");
        assert_eq!(kept(&network), before);
        let _ = network.updates(A, true).await.expect("drained");
        network
            .clear_history(A, &direct, 0, 0, false)
            .await
            .expect("cleared");
        assert_eq!(kept(&network), 0);
        // The device that cleared it hears which messages went.
        let events = network.updates(A, false).await.expect("events");
        let told = events.iter().find_map(|event| match event {
            LiveEvent::Deleted { message_ids, .. } => Some(message_ids.len()),
            _ => None,
        });
        assert_eq!(told, Some(before));
    }

    #[tokio::test]
    async fn topics_and_pins_are_kept_as_set() {
        let network = online("topics").await;
        let forum = network.create_forum(A, "Forum").await.expect("made");
        let topic = network
            .create_topic(A, &forum, "News")
            .await
            .expect("topic");
        let id = topic.id;
        network
            .edit_topic(A, &forum, id, "Olds", Some("901"))
            .await
            .expect("named");
        network
            .set_topic_closed(A, &forum, id, true)
            .await
            .expect("closed");
        network
            .set_topic_pinned(A, &forum, id, true)
            .await
            .expect("pinned");
        let row = network.forum_topic(A, &forum, id).await.expect("row");
        assert_eq!(
            (row.info.name.as_str(), row.info.emoji.as_str()),
            ("Olds", "901")
        );
        assert!(row.info.closed && row.pinned && !row.muted);

        let group = own(&network).await;
        for chat in [&forum, &group] {
            network.set_pinned(A, chat, true, false).await.expect("pin");
        }
        let order = [forum.clone(), group.clone()];
        network.order_pinned(A, &order, false).await.expect("order");
        let rows = network.chat_previews(A).await.expect("rows");
        assert_eq!(rows[0].id, forum);
        assert_eq!(rows[1].id, group);
    }

    #[tokio::test]
    async fn a_profile_tells_of_common_groups() {
        let network = online("related").await;
        let direct = network.read(|_| {
            let who = Who::device(A);
            State::chat_id(who, crate::world::keys::DIRECT, None)
        });
        let profile = network.chat_profile(A, &direct).await.expect("profile");
        let groups = network.common_groups(A, &direct, None).await;
        let groups = groups.expect("groups");
        assert_eq!(groups.total, profile.common);
        assert!(groups.chats.iter().any(|chat| chat.title == "Test group"));
        let group = chat(&network, "Test group").await;
        assert!(network.common_groups(A, &group, None).await.is_err());
    }
}
