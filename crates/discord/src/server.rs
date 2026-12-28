//! What a server says of itself: its roles, its emoji, and what this
//! account may do in each of its channels.
//!
//! The rights are worked out as Discord's documentation gives it
//! ("Permissions", "Permission Hierarchy"): the roles' together, then a
//! channel's own exceptions for everyone, for the roles, for the person. A
//! thread has its channel's.

use std::collections::{HashMap, HashSet};

use serde::Deserialize;
use serde_json::Value;
use twilight_model::channel::ChannelType;

use crate::model::TopicKind;
use crate::proto::gateway::{ReadyGuild, WireGuildChannel};
use crate::text::Names;

/// The rights this client asks about, as bits of Discord's.
pub mod right {
    pub const CREATE_INVITE: u64 = 1;
    pub const KICK_MEMBERS: u64 = 1 << 1;
    pub const BAN_MEMBERS: u64 = 1 << 2;
    pub const ADMINISTRATOR: u64 = 1 << 3;
    pub const MANAGE_CHANNELS: u64 = 1 << 4;
    pub const MANAGE_SERVER: u64 = 1 << 5;
    pub const VIEW_AUDIT_LOG: u64 = 1 << 7;
    pub const VIEW_CHANNEL: u64 = 1 << 10;
    pub const SEND_MESSAGES: u64 = 1 << 11;
    pub const MANAGE_MESSAGES: u64 = 1 << 13;
    pub const READ_MESSAGE_HISTORY: u64 = 1 << 16;
    pub const EMBED_LINKS: u64 = 1 << 14;
    pub const ATTACH_FILES: u64 = 1 << 15;
    pub const USE_EXTERNAL_EMOJIS: u64 = 1 << 18;
    pub const CHANGE_NICKNAME: u64 = 1 << 26;
    pub const MANAGE_ROLES: u64 = 1 << 28;
    pub const MANAGE_EVENTS: u64 = 1 << 33;
    pub const CREATE_EVENTS: u64 = 1 << 44;
    pub const MANAGE_THREADS: u64 = 1 << 34;
    pub const CREATE_PUBLIC_THREADS: u64 = 1 << 35;
    pub const SEND_MESSAGES_IN_THREADS: u64 = 1 << 38;
    pub const MODERATE_MEMBERS: u64 = 1 << 40;
    pub const SEND_VOICE_MESSAGES: u64 = 1 << 46;
    pub const SEND_POLLS: u64 = 1 << 49;
    pub const PIN_MESSAGES: u64 = 1 << 51;
    pub const BYPASS_SLOWMODE: u64 = 1 << 52;
}

/// Rights come as a number in a string.
fn bits(value: &Value) -> u64 {
    match value {
        Value::String(text) => text.parse().unwrap_or(0),
        other => other.as_u64().unwrap_or(0),
    }
}

fn text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        _ => String::new(),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Role {
    pub name: String,
    pub rights: u64,
    pub position: i64,
}

/// A role as Discord sends it, by its id.
pub fn role(value: &Value) -> Option<(String, Role)> {
    let id = text(&value["id"]);
    (!id.is_empty()).then(|| {
        (
            id,
            Role {
                name: text(&value["name"]),
                rights: bits(&value["permissions"]),
                position: value["position"].as_i64().unwrap_or(0),
            },
        )
    })
}

/// One of a server's own emoji.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ServerEmoji {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub animated: bool,
    #[serde(default = "yes")]
    pub available: bool,
}

fn yes() -> bool {
    true
}

/// The emoji of a list this client can read, and may be used.
pub fn emoji(list: &[Value]) -> Vec<ServerEmoji> {
    list.iter()
        .filter_map(|emoji| ServerEmoji::deserialize(emoji).ok())
        .filter(|emoji| emoji.available)
        .collect()
}

/// A channel's exception, for a role or a person.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Exception {
    whose: String,
    allow: u64,
    deny: u64,
}

/// What a channel or thread adds to its server's rights.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Place {
    parent: Option<String>,
    thread: bool,
    /// The name of a category, and where among them it stands.
    category: Option<(i32, String)>,
    slow: i32,
    exceptions: Vec<Exception>,
}

fn place(channel: &WireGuildChannel) -> Place {
    let exceptions = channel
        .permission_overwrites
        .iter()
        .map(|exception| Exception {
            whose: text(&exception["id"]),
            allow: bits(&exception["allow"]),
            deny: bits(&exception["deny"]),
        })
        .collect();
    Place {
        parent: channel.parent_id.clone(),
        thread: channel.is_thread(),
        category: (channel.kind == ChannelType::GuildCategory)
            .then(|| (channel.position, channel.name.clone().unwrap_or_default())),
        slow: channel.rate_limit_per_user,
        exceptions,
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Server {
    pub id: String,
    pub title: String,
    pub(crate) owner: String,
    pub roles: HashMap<String, Role>,
    /// This account's roles in it.
    pub mine: HashSet<String>,
    /// Discord said which roles are this account's.
    knows_me: bool,
    /// This account's name in it; empty: its usual one.
    pub nick: String,
    /// A moderator silenced this account until then (Unix seconds).
    pub silenced_until: Option<i64>,
    pub emoji: Vec<ServerEmoji>,
    places: HashMap<String, Place>,
}

impl Server {
    /// `me`: this account; `members` those READY lists of the server, it
    /// among them.
    pub fn of(guild: &ReadyGuild, me: &str, members: &[Value]) -> Self {
        let owner = guild.properties.as_ref().map(|own| own.owner_id.clone());
        let mut server = Self {
            id: guild.id.clone(),
            title: guild.display_name(),
            owner: owner
                .flatten()
                .or(guild.owner_id.clone())
                .unwrap_or_default(),
            roles: guild.roles.iter().filter_map(role).collect(),
            mine: HashSet::new(),
            knows_me: false,
            nick: String::new(),
            silenced_until: None,
            emoji: emoji(&guild.emojis),
            places: HashMap::new(),
        };
        for channel in guild.channels.iter().chain(&guild.threads) {
            server.hear_channel(channel);
        }
        for member in guild.members.iter().chain(members) {
            server.hear_member(me, member);
        }
        server
    }

    pub fn hear_channel(&mut self, channel: &WireGuildChannel) {
        self.places.insert(channel.id.clone(), place(channel));
    }

    pub(crate) fn has_channel(&self, channel: &str) -> bool {
        self.places.contains_key(channel)
    }

    /// The categories this account sees, in their order: ids and names.
    pub(crate) fn categories(&self) -> Vec<(String, String)> {
        let mut named: Vec<_> = self
            .places
            .iter()
            .filter_map(|(id, place)| {
                let (position, name) = place.category.as_ref()?;
                (name != "___hidden___").then_some((position, id, name))
            })
            .collect();
        named.sort();
        let named = named.into_iter();
        named
            .map(|(_, id, name)| (id.clone(), name.clone()))
            .collect()
    }

    /// The name of the category a channel is in.
    pub(crate) fn category_of(&self, channel: &str) -> Option<String> {
        let place = self.places.get(channel).filter(|place| !place.thread)?;
        let above = self.places.get(place.parent.as_ref()?)?;
        above.category.as_ref().map(|(_, name)| name.clone())
    }

    /// Seconds between two messages of one person there.
    pub fn slow(&self, channel: &str) -> i32 {
        self.places.get(channel).map_or(0, |place| place.slow)
    }

    /// What a channel allows and denies everyone.
    pub fn everyone_in(&self, channel: &str) -> (u64, u64) {
        let place = self.places.get(channel);
        let mut all = place.into_iter().flat_map(|place| &place.exceptions);
        all.find(|one| one.whose == self.id)
            .map_or((0, 0), |one| (one.allow, one.deny))
    }

    /// A member's roles, name and silence, kept when the member is this account.
    pub fn hear_member(&mut self, me: &str, member: &Value) {
        let user = match &member["user_id"] {
            Value::Null => text(&member["user"]["id"]),
            id => text(id),
        };
        if let (true, Some(roles)) = (user == me, member["roles"].as_array()) {
            self.mine = roles.iter().map(text).collect();
            self.knows_me = true;
            self.nick = text(&member["nick"]);
            let until = member["communication_disabled_until"].as_str();
            self.silenced_until = until.and_then(crate::proto::gateway::seconds_of);
        }
    }

    /// What this account (`me`) may do in a channel or thread, as bits.
    pub fn rights(&self, me: &str, channel: &str) -> u64 {
        if !me.is_empty() && self.owner == me {
            return u64::MAX;
        }
        // Everyone's role has the server's id.
        let rights_of = |role: &str| self.roles.get(role).map_or(0, |role| role.rights);
        let base = self
            .mine
            .iter()
            .fold(rights_of(&self.id), |all, role| all | rights_of(role));
        if base & right::ADMINISTRATOR != 0 {
            return u64::MAX;
        }
        let place = self.places.get(channel);
        let place = place
            .filter(|place| place.thread)
            .and_then(|thread| self.places.get(thread.parent.as_deref()?))
            .or(place);
        let Some(place) = place else {
            return base;
        };
        let mut rights = base;
        let mut change = |whose: &dyn Fn(&str) -> bool| {
            let found = place.exceptions.iter().filter(|one| whose(&one.whose));
            let (allow, deny) = found.fold((0, 0), |(allow, deny), one| {
                (allow | one.allow, deny | one.deny)
            });
            rights = rights & !deny | allow;
        };
        change(&|whose| whose == self.id);
        change(&|whose| self.mine.contains(whose));
        change(&|whose| whose == me);
        if rights & right::VIEW_CHANNEL == 0 {
            return 0;
        }
        rights
    }

    /// Whether this account has `right` there; yes where Discord did not say
    /// enough to tell.
    fn allows(&self, me: &str, channel: &str, right: u64) -> bool {
        !self.knows_me
            || self.roles.is_empty()
            || !self.places.contains_key(channel)
            || self.rights(me, channel) & right != 0
    }

    /// Whether this account sees the channel. Discord names all of a
    /// server's, also those closed to the account.
    pub fn sees(&self, me: &str, channel: &str) -> bool {
        self.allows(me, channel, right::VIEW_CHANNEL)
    }

    /// Whether this account may read what was written there before.
    pub fn may_look_back(&self, me: &str, channel: &str) -> bool {
        self.sees(me, channel) && self.allows(me, channel, right::READ_MESSAGE_HISTORY)
    }

    /// Whether this account may write there: a thread asks for a right of
    /// its own.
    pub fn may_write(&self, me: &str, channel: &str) -> bool {
        let thread = self.places.get(channel).is_some_and(|place| place.thread);
        let needed = if thread {
            right::SEND_MESSAGES_IN_THREADS
        } else {
            right::SEND_MESSAGES
        };
        !self.places.contains_key(channel) || self.rights(me, channel) & needed != 0
    }
}

impl crate::model::ClientStateCache {
    /// Takes in a server's own changes (`GUILD_UPDATE`): what it is called,
    /// its picture and its owner. What the event leaves out stays.
    pub fn hear_server_details(&mut self, data: &Value) {
        // Beside each other, or in `properties` as READY has them.
        let own = match &data["properties"] {
            Value::Null => data,
            own => own,
        };
        let id = text(&data["id"]);
        let name = own["name"].as_str();
        if let Some(server) = self.servers.get_mut(&id) {
            if let Some(name) = name {
                name.clone_into(&mut server.title);
            }
            if let Some(owner) = own["owner_id"].as_str() {
                owner.clone_into(&mut server.owner);
            }
        }
        if let Some(forum) = self.forums.get_mut(&id) {
            if let Some(name) = name {
                name.clone_into(&mut forum.title);
            }
            if let Some(icon) = own.get("icon") {
                forum.icon_url = crate::model::forum_icon_url(&id, icon.as_str());
            }
        }
        if let Some(name) = name {
            for stickers in self.stickers.iter_mut().filter(|own| own.server == id) {
                name.clone_into(&mut stickers.title);
            }
        }
    }

    /// Forgets a channel or thread that was deleted, and a channel's threads
    /// with it: Discord names only the channel. Answers those the lists had.
    pub fn forget_channel(&mut self, server: &str, channel: &str) -> Vec<String> {
        let mut gone = vec![channel.to_owned()];
        if let Some(known) = self.servers.get_mut(server) {
            let threads = known
                .places
                .iter()
                .filter(|(_, place)| place.thread && place.parent.as_deref() == Some(channel));
            gone.extend(threads.map(|(id, _)| id.clone()));
            known.places.retain(|id, _| !gone.contains(id));
        }
        self.categorise(server);
        self.topic_to_forum.retain(|id, _| !gone.contains(id));
        let Some(forum) = self.forums.get_mut(server) else {
            return Vec::new();
        };
        gone.retain(|id| forum.topics.iter().any(|topic| topic.id == *id));
        forum.topics.retain(|topic| !gone.contains(&topic.id));
        forum.mentions = forum.topics.iter().map(|topic| topic.mentions).sum();
        self.quieten();
        gone
    }

    /// Tells each channel anew which category it is in.
    pub(crate) fn categorise(&mut self, server: &str) {
        let (Some(forum), Some(known)) = (self.forums.get_mut(server), self.servers.get(server))
        else {
            return;
        };
        for topic in &mut forum.topics {
            if topic.kind != TopicKind::Thread {
                topic.category = known.category_of(&topic.id);
            }
        }
    }

    /// Takes in what the Gateway says changed of a server: a role, its emoji,
    /// or this account's roles in it.
    pub fn hear_server_change(&mut self, event: &str, data: &Value) {
        let me = self.account.as_ref().map(|own| own.id.clone());
        let Some(server) = self.servers.get_mut(&text(&data["guild_id"])) else {
            return;
        };
        match event {
            "GUILD_ROLE_CREATE" | "GUILD_ROLE_UPDATE" => {
                if let Some((id, role)) = role(&data["role"]) {
                    let mut names = self.names.write().expect("names lock");
                    names.roles.insert(id.clone(), role.name.clone());
                    server.roles.insert(id, role);
                }
            }
            "GUILD_ROLE_DELETE" => {
                server.roles.remove(&text(&data["role_id"]));
            }
            "GUILD_MEMBER_UPDATE" => server.hear_member(&me.unwrap_or_default(), data),
            "GUILD_EMOJIS_UPDATE" => {
                server.emoji = emoji(data["emojis"].as_array().map_or(&[], Vec::as_slice));
                let mut names = self.names.write().expect("names lock");
                names.hear_emoji(&server.emoji);
            }
            _ => {}
        }
    }
}

impl Names {
    fn hear_emoji(&mut self, list: &[ServerEmoji]) {
        for one in list {
            let moves = if one.animated { "a" } else { "" };
            let text = format!("<{moves}:{}:{}>", one.name, one.id);
            self.emoji.entry(one.name.clone()).or_insert(text);
            if one.animated {
                self.moving.insert(one.id.clone());
            }
        }
    }

    /// Keeps what a server's channels, roles and emoji are called.
    pub fn hear_server(&mut self, guild: &ReadyGuild) {
        for channel in guild.channels.iter().chain(&guild.threads) {
            if let Some(name) = &channel.name {
                self.channels.insert(channel.id.clone(), name.clone());
            }
        }
        let roles = guild.roles.iter().filter_map(role);
        self.roles.extend(roles.map(|(id, role)| (id, role.name)));
        self.hear_emoji(&emoji(&guild.emojis));
    }
}

#[cfg(test)]
mod tests {
    use super::{right, Server};
    use crate::proto::gateway::ReadyGuild;
    use crate::text::Names;
    use serde_json::json;

    fn guild() -> ReadyGuild {
        serde_json::from_value(json!({
            "id": "1",
            "properties": {"id": "1", "name": "Den", "owner_id": "77"},
            "roles": [
                {"id": "1", "name": "@everyone", "permissions": (right::VIEW_CHANNEL | right::SEND_MESSAGES).to_string()},
                {"id": "2", "name": "Mods", "permissions": right::MANAGE_MESSAGES.to_string(), "position": 3},
                {"id": "3", "name": "Boss", "permissions": "8"}
            ],
            "emojis": [
                {"id": "50", "name": "party", "animated": true},
                {"id": "51", "name": "gone", "available": false},
                {"name": "broken"}
            ],
            "channels": [
                {"id": "10", "type": 0, "name": "general"},
                {"id": "11", "type": 0, "name": "news", "permission_overwrites": [
                    {"id": "1", "type": 0, "allow": "0", "deny": right::SEND_MESSAGES.to_string()},
                    {"id": "2", "type": 0, "allow": right::SEND_MESSAGES.to_string(), "deny": "0"}
                ]},
                {"id": "12", "type": 0, "name": "secret", "permission_overwrites": [
                    {"id": "1", "type": 0, "allow": "0", "deny": right::VIEW_CHANNEL.to_string()}
                ]}
            ],
            "threads": [{"id": "20", "type": 11, "name": "a thread", "parent_id": "11"}]
        }))
        .expect("a server")
    }

    fn server(me: &str, roles: &[&str]) -> Server {
        Server::of(&guild(), me, &[json!({"user_id": me, "roles": roles})])
    }

    #[test]
    fn rights_come_from_roles_and_a_channels_exceptions() {
        let plain = server("5", &[]);
        assert!(plain.may_write("5", "10"));
        assert!(!plain.may_write("5", "11"));
        assert_eq!(plain.rights("5", "12"), 0);
        assert_eq!(plain.rights("5", "10") & right::MANAGE_MESSAGES, 0);
        let moderator = server("5", &["2"]);
        assert!(moderator.may_write("5", "11"));
        assert_ne!(moderator.rights("5", "10") & right::MANAGE_MESSAGES, 0);
        // A thread has its channel's exceptions, and a right of its own.
        assert_ne!(moderator.rights("5", "20") & right::SEND_MESSAGES, 0);
        assert!(!moderator.may_write("5", "20"));
        for boss in [server("5", &["3"]), server("77", &[])] {
            let me = if boss.mine.is_empty() { "77" } else { "5" };
            assert_eq!(boss.rights(me, "12"), u64::MAX);
        }
        // One not heard of is not closed.
        assert!(plain.may_write("5", "99"));
    }

    #[test]
    fn a_servers_new_name_and_a_deleted_channel_are_heard() {
        let mut state = crate::model::ClientStateCache::default();
        state.add_server(&guild(), "5", &[]);
        state.hear_server_details(
            &json!({"id": "1", "name": "Cave", "owner_id": "5", "icon": "ab"}),
        );
        assert_eq!(state.forums["1"].title, "Cave");
        assert!(state.forums["1"].icon_url.is_some());
        assert_eq!(state.servers["1"].rights("5", "12"), u64::MAX);
        // What is left out stays; a picture taken off is sent as null.
        state.hear_server_details(&json!({"id": "1", "icon": null}));
        assert_eq!(state.forums["1"].title, "Cave");
        assert_eq!(state.forums["1"].icon_url, None);
        // A channel takes its threads along.
        assert_eq!(state.forget_channel("1", "11"), ["11", "20"]);
        assert_eq!(state.forget_channel("1", "11"), Vec::<String>::new());
        let left = state.forum_topics("1");
        let left: Vec<_> = left.iter().map(|topic| topic.name.as_str()).collect();
        assert_eq!(left, ["general", "secret"]);
        assert_eq!(state.resolve_route("20", None), ("20".to_owned(), None));
    }

    #[test]
    fn its_emoji_and_names_are_kept() {
        let server = server("5", &[]);
        assert_eq!(server.emoji.len(), 1);
        let mut names = Names::default();
        names.hear_server(&guild());
        assert_eq!(names.roles["2"], "Mods");
        assert_eq!(names.channels["20"], "a thread");
        assert!(names.moving.contains("50"));
    }
}
