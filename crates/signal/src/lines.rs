//! Grey lines: what happened in a chat, among its messages.
//!
//! A change to a group comes with the message that tells of it, signed by
//! Signal's server and locked with the group's key. The group itself is
//! presage's to follow; only the lines are made here.

use std::collections::BTreeSet;
use std::sync::OnceLock;

use crm_chat_account_kit::model::{part_id, Message};
use crm_chat_account_kit::Hub;
use crm_chat_core::{Sender, ServiceEvent};
use crm_chat_network::Result;
use presage::libsignal_service::configuration::{ServiceConfiguration, SignalServers};
use presage::libsignal_service::groups_v2::{
    AccessRequired, GroupChange, GroupChanges, GroupOperations, Role,
};
use presage::libsignal_service::prelude::{
    GroupMasterKey, GroupSecretParams, ProtobufMessage, Uuid,
};
use presage::libsignal_service::proto::{self, data_message, DataMessage};
use presage::model::groups::Group;
use serde::{Deserialize, Serialize};

use crate::convert::message_id;

/// Puts a line in `chat`: `who` did it at `time`.
pub fn tell(hub: &Hub, chat: &str, time: u64, who: Uuid, event: ServiceEvent) -> Result<()> {
    tell_all(hub, chat, time, who, vec![event])
}

/// A line for each of the things `who` did at once.
pub fn tell_all(
    hub: &Hub,
    chat: &str,
    time: u64,
    who: Uuid,
    events: Vec<ServiceEvent>,
) -> Result<()> {
    let mine = who.to_string() == hub.me();
    for (index, event) in events.into_iter().enumerate() {
        hub.message(row(chat, time, who, index, event, mine), None)?;
    }
    Ok(())
}

/// The line for the thing `index` of those `who` did at `time`.
pub fn row(
    chat: &str,
    time: u64,
    who: Uuid,
    index: usize,
    event: ServiceEvent,
    mine: bool,
) -> Message {
    Message {
        id: part_id(&message_id(time, who), index),
        chat: chat.to_owned(),
        at: i64::try_from(time).unwrap_or(i64::MAX),
        outgoing: mine,
        sender: who.to_string(),
        service: Some(event),
        ..Message::default()
    }
}

/// What `author`'s message says happened in the chat. `None`: it is an
/// ordinary message.
pub fn read(
    author: Uuid,
    data: &DataMessage,
    name: &dyn Fn(Uuid) -> String,
) -> Option<(Uuid, Vec<ServiceEvent>)> {
    let timer = data_message::Flags::ExpirationTimerUpdate as u32;
    if data.flags() & timer != 0 {
        let seconds = i32::try_from(data.expire_timer()).unwrap_or(i32::MAX);
        return Some((author, vec![ServiceEvent::Timer { seconds }]));
    }
    let group = data.group_v2.as_ref()?;
    let bytes = group
        .group_change
        .as_ref()
        .filter(|bytes| !bytes.is_empty())?;
    let told = group
        .master_key
        .as_deref()
        .and_then(|key| key.try_into().ok())
        .zip(proto::GroupChange::decode(bytes.as_slice()).ok())
        .and_then(|(key, change)| of(&key, change, name));
    Some(told.unwrap_or((author, Vec::new())))
}

/// The lines for a change to the group with this key, and who made it.
/// `None` if Signal's server did not sign it: anyone in the group could have
/// made one up.
pub fn of(
    key: &[u8; 32],
    change: proto::GroupChange,
    name: &dyn Fn(Uuid) -> String,
) -> Option<(Uuid, Vec<ServiceEvent>)> {
    let changes = changes(key, change)?;
    // The change says who made it; whoever sent it only passes it on.
    Some((changes.editor.into(), events(&changes, name)))
}

/// A group as it was last seen here. presage sends the new version of a group
/// without the change that made it, so what someone with this app did shows
/// only by what is another now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seen {
    pub version: u32,
    title: String,
    members: BTreeSet<Uuid>,
    /// `None` where an older build kept this: nothing is told of it then.
    #[serde(default)]
    more: Option<More>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct More {
    admins: BTreeSet<Uuid>,
    /// In seconds; 0: none.
    timer: u32,
    description: String,
    /// The picture's path; "": none.
    picture: String,
}

impl From<&Group> for Seen {
    fn from(group: &Group) -> Self {
        Self {
            version: group.revision,
            title: group.title.clone(),
            members: group.members.iter().map(|one| one.aci.into()).collect(),
            more: Some(More {
                admins: group
                    .members
                    .iter()
                    .filter(|one| one.role == Role::Administrator)
                    .map(|one| one.aci.into())
                    .collect(),
                timer: group
                    .disappearing_messages_timer
                    .as_ref()
                    .map_or(0, |timer| timer.duration),
                description: group.description.clone().unwrap_or_default(),
                picture: group.avatar.clone(),
            }),
        }
    }
}

impl Seen {
    /// What `who` did to make `now` of this. Nothing when more than one
    /// change lies between: others may have made the rest.
    pub fn until(&self, now: &Seen, who: Uuid, name: &dyn Fn(Uuid) -> String) -> Vec<ServiceEvent> {
        if !self.just_before(now) {
            return Vec::new();
        }
        let of = |some: &BTreeSet<Uuid>, others: &BTreeSet<Uuid>| {
            let ids = some.difference(others).filter(|one| **one != who);
            ids.map(|one| Sender {
                id: one.to_string(),
                name: String::new(),
            })
            .collect::<Vec<_>>()
        };
        let mut events = Vec::new();
        match (self.members.contains(&who), now.members.contains(&who)) {
            (true, false) => events.push(ServiceEvent::Left),
            (false, true) => events.push(ServiceEvent::Joined),
            _ => {}
        }
        let (added, removed) = (
            of(&now.members, &self.members),
            of(&self.members, &now.members),
        );
        if !added.is_empty() {
            events.push(ServiceEvent::Added { who: added });
        }
        if !removed.is_empty() {
            events.push(ServiceEvent::Removed { who: removed });
        }
        if self.title != now.title {
            events.push(ServiceEvent::Renamed {
                title: now.title.clone(),
            });
        }
        if let (Some(before), Some(after)) = (&self.more, &now.more) {
            // In the group before and after: who came or left is told above.
            for one in self.members.intersection(&now.members) {
                match (before.admins.contains(one), after.admins.contains(one)) {
                    (false, true) => events.push(ranked(&name(*one), true)),
                    (true, false) => events.push(ranked(&name(*one), false)),
                    _ => {}
                }
            }
            if before.timer != after.timer {
                events.push(timed(after.timer));
            }
            if before.description != after.description {
                events.push(described(!after.description.is_empty()));
            }
            if before.picture != after.picture {
                events.push(pictured(&after.picture));
            }
        }
        events
    }

    /// Whether one change made `now` of this.
    pub fn just_before(&self, now: &Seen) -> bool {
        now.version == self.version + 1
    }
}

/// The line for how `me` came into the group, where `version` is the one that
/// did it and `who` told of it. Whoever makes a version is the one to tell.
pub fn let_in(group: &Group, version: u32, who: Uuid, me: Uuid) -> Option<ServiceEvent> {
    let new = group
        .members
        .iter()
        .filter(|one| one.joined_at_revision == version)
        .map(|one| Uuid::from(one.aci))
        .collect::<BTreeSet<_>>();
    if !new.contains(&me) {
        return None;
    }
    if who == me || new.contains(&who) {
        return (who == me).then_some(ServiceEvent::Joined);
    }
    let who = new.into_iter().map(|one| Sender {
        id: one.to_string(),
        name: String::new(),
    });
    Some(ServiceEvent::Added { who: who.collect() })
}

fn did(text: &str) -> ServiceEvent {
    ServiceEvent::Did {
        text: text.to_owned(),
    }
}

fn ranked(name: &str, admin: bool) -> ServiceEvent {
    did(&if admin {
        format!("made {name} an admin")
    } else {
        format!("made {name} no longer an admin")
    })
}

fn timed(seconds: u32) -> ServiceEvent {
    ServiceEvent::Timer {
        seconds: i32::try_from(seconds).unwrap_or(i32::MAX),
    }
}

fn described(some: bool) -> ServiceEvent {
    did(if some {
        "changed the group's description"
    } else {
        "removed the group's description"
    })
}

fn pictured(path: &str) -> ServiceEvent {
    if path.is_empty() {
        ServiceEvent::PhotoRemoved
    } else {
        ServiceEvent::PhotoChanged
    }
}

/// Only admins write from now on, or everyone again.
pub fn silenced(only_admins: bool) -> ServiceEvent {
    did(if only_admins {
        "let only admins write"
    } else {
        "let everyone write"
    })
}

/// What a group's [`Seen`] is kept under.
pub fn seen_key(chat: &str) -> String {
    format!("seen/{chat}")
}

pub fn seen(hub: &Hub, chat: &str) -> Option<Seen> {
    serde_json::from_str(&hub.kept(&seen_key(chat))?).ok()
}

/// The group whose change in this message takes `me` out of it, and the version
/// the group has with that change.
pub fn put_out(data: &DataMessage, me: Uuid) -> Option<([u8; 32], u32)> {
    let group = data.group_v2.as_ref()?;
    let key = group.master_key.as_deref()?.try_into().ok()?;
    let change = proto::GroupChange::decode(group.group_change()).ok()?;
    let changes = changes(&key, change)?;
    takes_out(&changes, me).then_some((key, changes.version))
}

fn takes_out(changes: &GroupChanges, me: Uuid) -> bool {
    let out = |change: &GroupChange| matches!(change, GroupChange::DeleteMember(who) if Uuid::from(*who) == me);
    changes.changes.iter().any(out)
}

/// Whether a message only says which version of the group is the newest; a
/// new group's first message has version 0.
pub fn only_group(data: &DataMessage) -> Option<u32> {
    let group = data.group_v2.as_ref()?;
    // Nothing but what every message has.
    let empty = DataMessage {
        group_v2: data.group_v2.clone(),
        timestamp: data.timestamp,
        profile_key: data.profile_key.clone(),
        expire_timer: data.expire_timer,
        expire_timer_version: data.expire_timer_version,
        required_protocol_version: data.required_protocol_version,
        flags: data.flags,
        ..DataMessage::default()
    };
    (data.flags() == 0 && group.group_change().is_empty() && empty == *data)
        .then(|| group.revision())
}

fn changes(key: &[u8; 32], change: proto::GroupChange) -> Option<GroupChanges> {
    static SIGNAL: OnceLock<ServiceConfiguration> = OnceLock::new();
    let signal = SIGNAL.get_or_init(|| SignalServers::Production.into());
    let signature = change.server_signature.as_slice().try_into().ok()?;
    let signed = signal
        .zkgroup_server_public_params
        .verify_signature(&change.actions, signature);
    if signed.is_err() {
        tracing::warn!("a change to a group was not signed by Signal: not shown");
        return None;
    }
    let secret = GroupSecretParams::derive_from_master_key(GroupMasterKey::new(*key));
    match GroupOperations::new(secret).decrypt_group_change(change) {
        Ok(changes) => Some(changes),
        Err(error) => {
            tracing::warn!("a change to a group could not be read: {error}");
            None
        }
    }
}

/// The lines for a change; what shows nowhere (a profile key) has none.
fn events(changes: &GroupChanges, name: &dyn Fn(Uuid) -> String) -> Vec<ServiceEvent> {
    let editor = Uuid::from(changes.editor);
    let person = |who: Uuid| Sender {
        id: who.to_string(),
        name: String::new(),
    };
    let (mut added, mut removed, mut events) = (Vec::new(), Vec::new(), Vec::new());
    for change in &changes.changes {
        match change {
            GroupChange::NewMember(member) => {
                let who = Uuid::from(member.aci);
                if who == editor {
                    events.push(ServiceEvent::Joined);
                } else {
                    added.push(person(who));
                }
            }
            GroupChange::PromotePendingMember { .. }
            | GroupChange::PromotePendingPniAciMemberProfileKey(_) => {
                events.push(ServiceEvent::Joined);
            }
            GroupChange::PromoteRequestingMember { aci, .. } => added.push(person((*aci).into())),
            GroupChange::DeleteMember(aci) => {
                let who = Uuid::from(*aci);
                if who == editor {
                    events.push(ServiceEvent::Left);
                } else {
                    removed.push(person(who));
                }
            }
            GroupChange::NewPendingMember(member) => {
                let who = name(member.address.raw_uuid());
                events.push(did(&format!("invited {who}")));
            }
            GroupChange::DeletePendingMember(who) if who.raw_uuid() == editor => {
                events.push(did("declined the invitation"));
            }
            GroupChange::DeletePendingMember(_) => events.push(did("took back an invitation")),
            GroupChange::NewRequestingMember(_) => events.push(did("asked to join")),
            GroupChange::DeleteRequestingMember(aci) if Uuid::from(*aci) == editor => {
                events.push(did("no longer asks to join"));
            }
            GroupChange::DeleteRequestingMember(aci) => {
                let who = name((*aci).into());
                events.push(did(&format!("turned down {who}, who asked to join")));
            }
            GroupChange::ModifyMemberRole { aci, role } => {
                let who = name((*aci).into());
                events.push(ranked(&who, *role == Role::Administrator));
            }
            GroupChange::Title(title) => events.push(ServiceEvent::Renamed {
                title: title.clone(),
            }),
            GroupChange::Avatar(path) => events.push(pictured(path)),
            GroupChange::Timer(timer) => {
                events.push(timed(timer.as_ref().map_or(0, |timer| timer.duration)));
            }
            GroupChange::Description(text) => {
                let some = text.as_ref().is_some_and(|text| !text.is_empty());
                events.push(described(some));
            }
            GroupChange::AnnouncementOnly(on) => events.push(silenced(*on)),
            GroupChange::AttributeAccess(who) => {
                let who = allowed(*who);
                events.push(did(&format!("let {who} change what the group is called")));
            }
            GroupChange::MemberAccess(who) => {
                events.push(did(&format!("let {} add people", allowed(*who))));
            }
            GroupChange::InviteLinkAccess(access) => events.push(did(match access {
                AccessRequired::Any => "turned on the group's link",
                AccessRequired::Administrator => {
                    "turned on the group's link, with admins' approval"
                }
                _ => "turned off the group's link",
            })),
            GroupChange::InviteLinkPassword(_) => events.push(did("made a new link for the group")),
            GroupChange::TerminateGroup => events.push(did("ended the group")),
            GroupChange::ModifyMemberProfileKey { .. }
            | GroupChange::AddBannedMember(_)
            | GroupChange::DeleteBannedMember(_)
            | GroupChange::MemberLabel { .. }
            | GroupChange::MemberLabelAccess(_) => {}
        }
    }
    // Turning the link on makes its password as well: one line.
    let on = |event: &ServiceEvent| matches!(event, ServiceEvent::Did { text } if text.starts_with("turned on the group's link"));
    if events.iter().any(on) {
        events.retain(|event| *event != did("made a new link for the group"));
    }
    if !added.is_empty() {
        events.push(ServiceEvent::Added { who: added });
    }
    if !removed.is_empty() {
        events.push(ServiceEvent::Removed { who: removed });
    }
    events
}

fn allowed(access: AccessRequired) -> &'static str {
    match access {
        AccessRequired::Administrator => "only admins",
        _ => "every member",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use presage::libsignal_service::proto::GroupContextV2;
    use presage::libsignal_service::protocol::Aci;

    const ANN: Uuid = Uuid::from_u128(2);
    const BOB: Uuid = Uuid::from_u128(3);

    fn told(changes: Vec<GroupChange>) -> Vec<String> {
        let changes = GroupChanges {
            group_id: [0; 32],
            editor: Aci::from(ANN),
            version: 4,
            changes,
            change_epoch: 0,
        };
        let ann = Sender {
            id: ANN.to_string(),
            name: "Ann".into(),
        };
        let mut events = events(&changes, &|who| {
            if who == BOB { "Bob" } else { "someone" }.to_owned()
        });
        for event in &mut events {
            if let ServiceEvent::Added { who } | ServiceEvent::Removed { who } = event {
                // As the hub does.
                who.iter_mut().for_each(|one| one.name = "Bob".into());
            }
        }
        let words = events
            .iter()
            .map(|event| event.words(Some(&ann), false, ""));
        words.collect()
    }

    #[test]
    fn a_new_version_without_its_change_still_tells_who_left() {
        let seen = |version, title: &str, members: &[Uuid]| Seen {
            version,
            title: title.into(),
            members: members.iter().copied().collect(),
            more: None,
        };
        let name = |who| if who == BOB { "Bob" } else { "Ann" }.to_owned();
        let both = seen(3, "Team", &[ANN, BOB]);
        let alone = seen(4, "Team", &[ANN]);
        let bob = || {
            vec![Sender {
                id: BOB.to_string(),
                name: String::new(),
            }]
        };
        assert_eq!(both.until(&alone, BOB, &name), [ServiceEvent::Left]);
        assert_eq!(
            both.until(&alone, ANN, &name),
            [ServiceEvent::Removed { who: bob() }]
        );
        let again = seen(5, "Crew", &[ANN, BOB]);
        let title = "Crew".to_owned();
        assert_eq!(
            alone.until(&again, ANN, &name),
            [
                ServiceEvent::Added { who: bob() },
                ServiceEvent::Renamed { title }
            ]
        );
        assert_eq!(alone.until(&again, BOB, &name)[0], ServiceEvent::Joined);
        assert!(both.until(&again, ANN, &name).is_empty(), "two changes");
        assert!(again.until(&again, ANN, &name).is_empty());
    }

    #[test]
    fn what_else_is_new_in_a_version_is_told_too() {
        let name = |who| if who == BOB { "Bob" } else { "Ann" }.to_owned();
        let seen = |version, more: Option<More>| Seen {
            version,
            title: "Team".into(),
            members: [ANN, BOB].into(),
            more,
        };
        let plain = More {
            admins: [ANN].into(),
            ..More::default()
        };
        let told = |before: &More, after: &More| {
            let before = seen(3, Some(before.clone()));
            before.until(&seen(4, Some(after.clone())), ANN, &name)
        };
        let made = More {
            admins: [ANN, BOB].into(),
            ..plain.clone()
        };
        assert_eq!(told(&plain, &made), [did("made Bob an admin")]);
        assert_eq!(told(&made, &plain), [did("made Bob no longer an admin")]);
        let timer = More {
            timer: 86_400,
            ..plain.clone()
        };
        assert_eq!(
            told(&plain, &timer),
            [ServiceEvent::Timer { seconds: 86_400 }]
        );
        assert_eq!(told(&timer, &plain), [ServiceEvent::Timer { seconds: 0 }]);
        let text = More {
            description: "Where we meet".into(),
            ..plain.clone()
        };
        assert_eq!(
            told(&plain, &text),
            [did("changed the group's description")]
        );
        let picture = More {
            picture: "groups/x".into(),
            ..plain.clone()
        };
        assert_eq!(told(&plain, &picture), [ServiceEvent::PhotoChanged]);
        assert_eq!(told(&picture, &plain), [ServiceEvent::PhotoRemoved]);
        assert!(told(&plain, &plain).is_empty());

        // As an older build kept it.
        let older = format!(r#"{{"version":3,"title":"Team","members":["{ANN}","{BOB}"]}}"#);
        let older: Seen = serde_json::from_str(&older).expect("read");
        assert!(older.until(&seen(4, Some(made)), ANN, &name).is_empty());
    }

    #[test]
    fn only_whom_a_change_names_is_out() {
        let changes = |changes| GroupChanges {
            group_id: [0; 32],
            editor: Aci::from(ANN),
            version: 4,
            changes,
            change_epoch: 0,
        };
        let out = changes(vec![GroupChange::DeleteMember(Aci::from(BOB))]);
        assert!(takes_out(&out, BOB));
        assert!(!takes_out(&out, ANN));
        assert!(!takes_out(&changes(vec![GroupChange::TerminateGroup]), BOB));
        assert_eq!(put_out(&DataMessage::default(), BOB), None);
    }

    #[test]
    fn a_change_to_a_group_is_told_in_lines() {
        let (ann, bob) = (Aci::from(ANN), Aci::from(BOB));
        assert_eq!(
            told(vec![
                GroupChange::Title("Trip".into()),
                GroupChange::Avatar(String::new()),
                GroupChange::Timer(None),
                GroupChange::ModifyMemberRole {
                    aci: bob,
                    role: Role::Administrator
                },
                GroupChange::DeleteMember(bob),
            ]),
            [
                "Ann changed the name to “Trip”",
                "Ann removed the photo",
                "Ann turned off disappearing messages",
                "Ann made Bob an admin",
                "Ann removed Bob",
            ]
        );
        assert_eq!(told(vec![GroupChange::DeleteMember(ann)]), ["Ann left"]);
        assert_eq!(
            told(vec![
                GroupChange::InviteLinkPassword("x".into()),
                GroupChange::InviteLinkAccess(AccessRequired::Any),
            ]),
            ["Ann turned on the group's link"]
        );
        assert!(told(vec![GroupChange::DeleteBannedMember(bob.into())]).is_empty());
    }

    #[test]
    fn a_change_signal_did_not_sign_tells_nothing() {
        let change = proto::GroupChange {
            actions: Vec::new(),
            server_signature: vec![1; 64],
            change_epoch: 0,
        };
        let data = DataMessage {
            group_v2: Some(GroupContextV2 {
                master_key: Some(vec![7; 32]),
                revision: Some(3),
                group_change: Some(change.encode_to_vec()),
            }),
            ..Default::default()
        };
        assert_eq!(read(ANN, &data, &|_| String::new()), Some((ANN, vec![])));
    }

    #[test]
    fn a_message_that_only_tells_of_the_group_is_known() {
        let first = |revision| DataMessage {
            group_v2: Some(GroupContextV2 {
                master_key: Some(vec![7; 32]),
                revision: Some(revision),
                group_change: None,
            }),
            timestamp: Some(1),
            ..Default::default()
        };
        assert_eq!(only_group(&first(0)), Some(0));
        assert_eq!(only_group(&first(1)), Some(1));
        let text = DataMessage {
            body: Some("hi".into()),
            ..first(0)
        };
        assert_eq!(only_group(&text), None);
        let key = DataMessage {
            flags: Some(data_message::Flags::ProfileKeyUpdate as u32),
            ..first(0)
        };
        assert_eq!(only_group(&key), None);
        assert_eq!(only_group(&DataMessage::default()), None);
    }

    #[test]
    fn a_timer_set_in_a_private_chat_is_told() {
        let data = |timer| DataMessage {
            flags: Some(data_message::Flags::ExpirationTimerUpdate as u32),
            expire_timer: timer,
            ..Default::default()
        };
        let seconds = |timer| read(ANN, &data(timer), &|_| String::new()).expect("told").1;
        assert_eq!(seconds(Some(60)), [ServiceEvent::Timer { seconds: 60 }]);
        assert_eq!(seconds(None), [ServiceEvent::Timer { seconds: 0 }]);
        assert_eq!(read(ANN, &DataMessage::default(), &|_| String::new()), None);
    }
}
