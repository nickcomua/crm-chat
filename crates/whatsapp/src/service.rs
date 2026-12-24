//! The grey lines: who came and went, what an admin changed, calls. WhatsApp
//! has no messages for them: they come as notices of the group's, as call
//! signalling and as the phone's call log, and in the history as "stubs".
//! Each is kept as a message without a body, what happened beside it
//! (`service` in the store), and never goes to WhatsApp.
//!
//! Calls and the disappearing timer move the chat up and are its last
//! message, as on the phone; what goes on in a group only stands in it. None
//! counts as unread.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use crm_chat_core::{Sender, ServiceEvent};
use whatsapp_rust::prelude::Jid;
use whatsapp_rust::types::call::{CallAction, ElsewhereOutcome};
use whatsapp_rust::types::events::{GroupUpdate, PictureUpdate};
use whatsapp_rust::wacore::stanza::groups::{GroupNotificationAction, GroupParticipantInfo};
use whatsapp_rust::wacore_binary::Node;
use whatsapp_rust::waproto::whatsapp as wa;

use crate::live::chat_update;
use crate::model::{ChatKind, Update};
use crate::session::{store_error, Inner};
use crate::store::{Db, MessageRow};
use crate::{ids, timers, view, Error, Receipt};

/// Two lines of one kind this close (seconds) are one: a call is told by its
/// signalling and by the phone's log, a change by a notice and the history.
const SAME: i64 = 5;
/// Offers remembered until their call ends.
const OFFERS: usize = 64;

/// One line. Who did it is a JID (`None`: not said).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Line {
    pub id: String,
    pub by: Option<Jid>,
    pub ts: i64,
    pub event: ServiceEvent,
}

/// Whether the line moves its chat up and is its last message.
fn loud(event: &ServiceEvent) -> bool {
    matches!(
        event,
        ServiceEvent::Call { .. } | ServiceEvent::Timer { .. } | ServiceEvent::Created { .. }
    )
}

fn person(jid: &Jid) -> Sender {
    Sender {
        id: ids::bare(jid).to_string(),
        name: String::new(),
    }
}

pub(crate) fn is_own(db: &Db<'_>, jid: &Jid) -> rusqlite::Result<bool> {
    let id = ids::bare(jid).to_string();
    Ok(db.meta("account")?.as_deref() == Some(&id) || db.meta("lid")?.as_deref() == Some(&id))
}

/// This account's own number.
fn own(db: &Db<'_>) -> rusqlite::Result<Option<Jid>> {
    Ok(db.meta("account")?.as_deref().and_then(ids::parse))
}

/// Keeps a line; answers it when it is new, or says more than the one that
/// was here.
pub(crate) fn put(
    db: &Db<'_>,
    chat: &str,
    kind: ChatKind,
    line: &Line,
) -> rusqlite::Result<Option<MessageRow>> {
    let mut id = line.id.clone();
    let near = db.services_near(chat, line.ts, SAME)?;
    let same = near.iter().find(|(other, event)| {
        *other == id
            || match (event, &line.event) {
                (ServiceEvent::Call { .. }, ServiceEvent::Call { .. }) => true,
                (event, new) => event == new,
            }
    });
    if let Some((known, event)) = same {
        if *event == line.event {
            return Ok(None);
        }
        id = known.clone();
    }
    let from_me = match &line.by {
        Some(by) => is_own(db, by)?,
        None => false,
    };
    let row = MessageRow {
        chat: chat.to_owned(),
        id,
        sender: match &line.by {
            Some(by) if kind == ChatKind::Group && !from_me => ids::bare(by).to_string(),
            _ => String::new(),
        },
        from_me,
        ts: line.ts,
        receipt: Receipt::None,
        edited_text: None,
        deleted: false,
        server_id: None,
        body: Vec::new(),
    };
    db.put_service(&row, &line.event, loud(&line.event))?;
    Ok(Some(row))
}

/// What happened, with the names of those it happened to as they are known
/// now.
pub(crate) fn event_of(db: &Db<'_>, row: &MessageRow) -> rusqlite::Result<Option<ServiceEvent>> {
    if !row.body.is_empty() {
        return Ok(None);
    }
    let mut event = db.service(&row.chat, &row.id)?;
    if let Some(ServiceEvent::Added { who } | ServiceEvent::Removed { who }) = &mut event {
        for one in who {
            let own = ids::parse(&one.id).map_or(Ok(false), |jid| is_own(db, &jid))?;
            one.name = if own {
                "you".to_owned()
            } else {
                view::person_name(db, &one.id)?
            };
            one.id = view::person_key(db, &one.id)?;
        }
    }
    Ok(event)
}

/// The line's words, for the chat list and the thread.
pub(crate) fn words(
    db: &Db<'_>,
    row: &MessageRow,
    kind: ChatKind,
    event: &ServiceEvent,
) -> rusqlite::Result<String> {
    let by = if kind == ChatKind::Group {
        row.sender.as_str()
    } else {
        row.chat.as_str()
    };
    let sender = if by.is_empty() || row.from_me {
        None
    } else {
        Some(Sender {
            id: by.to_owned(),
            name: view::person_name(db, by)?,
        })
    };
    Ok(event.words(sender.as_ref(), row.from_me, ""))
}

fn did(text: impl Into<String>) -> ServiceEvent {
    ServiceEvent::Did { text: text.into() }
}

/// "Ann", "Ann and Bob": those an admin's change was about.
fn named(db: &Db<'_>, who: &[Jid]) -> rusqlite::Result<String> {
    let mut names = Vec::new();
    for jid in who {
        names.push(if is_own(db, jid)? {
            "you".to_owned()
        } else {
            view::person_name(db, &ids::bare(jid).to_string())?
        });
    }
    Ok(names.join(" and "))
}

/// People who came in: by themselves, or brought by `by`.
fn came(by: Option<&Jid>, who: Vec<Jid>, by_link: bool) -> Vec<(Option<Jid>, ServiceEvent)> {
    let alone = match (by, who.as_slice()) {
        (None, _) => true,
        (Some(by), [one]) => ids::bare(by) == ids::bare(one),
        _ => false,
    };
    if alone || by_link {
        return who
            .into_iter()
            .map(|one| (Some(one), ServiceEvent::Joined))
            .collect();
    }
    let who = who.iter().map(person).collect();
    vec![(by.cloned(), ServiceEvent::Added { who })]
}

/// People who are out: gone by themselves, or taken out by `by`.
fn went(by: Option<&Jid>, who: Vec<Jid>) -> Vec<(Option<Jid>, ServiceEvent)> {
    match (by, who.as_slice()) {
        (Some(by), [one]) if ids::bare(by) != ids::bare(one) => {}
        (Some(_), [_, _, ..]) => {}
        _ => {
            return who
                .into_iter()
                .map(|one| (Some(one), ServiceEvent::Left))
                .collect()
        }
    }
    let who = who.iter().map(person).collect();
    vec![(by.cloned(), ServiceEvent::Removed { who })]
}

/// The lines of a group's notice.
fn of_notice(
    db: &Db<'_>,
    by: Option<&Jid>,
    action: &GroupNotificationAction,
) -> rusqlite::Result<Vec<(Option<Jid>, ServiceEvent)>> {
    use GroupNotificationAction as Action;
    let jids = |who: &[GroupParticipantInfo]| -> Vec<Jid> {
        who.iter().map(|one| one.jid.clone()).collect()
    };
    let event = match action {
        Action::Add {
            participants,
            reason,
            ..
        } => {
            return Ok(came(
                by,
                jids(participants),
                reason.as_deref() == Some("invite"),
            ))
        }
        Action::Remove { participants, .. } => return Ok(went(by, jids(participants))),
        Action::Promote { participants, .. } => {
            did(format!("made {} an admin", named(db, &jids(participants))?))
        }
        Action::Demote { participants, .. } => did(format!(
            "made {} no longer an admin",
            named(db, &jids(participants))?
        )),
        Action::Subject { subject, .. } => ServiceEvent::Renamed {
            title: subject.clone(),
        },
        Action::Description { description, .. } => did(match description {
            Some(_) => "changed the group description",
            None => "removed the group description",
        }),
        Action::Locked { .. } => did("let only admins change the group"),
        Action::Unlocked => did("let everyone change the group"),
        Action::Announce => did("let only admins write"),
        Action::NotAnnounce => did("let everyone write"),
        Action::Ephemeral { expiration, .. } => ServiceEvent::Timer {
            seconds: i32::try_from(*expiration).unwrap_or(i32::MAX),
        },
        Action::MembershipApprovalMode { enabled, .. } => did(if *enabled {
            "let admins approve who joins"
        } else {
            "let people join without approval"
        }),
        Action::Invite { .. } => ServiceEvent::Joined,
        Action::RevokeInvite => did("reset the invite link"),
        Action::Link { link_type, .. } if link_type == "parent_group" => {
            did("put this group into a community")
        }
        Action::Unlink { unlink_type, .. } if unlink_type == "parent_group" => {
            did("took this group out of its community")
        }
        // To someone added to a group that was there, WhatsApp says this and
        // not `Add`; only a new group's is of the type "new".
        Action::Create { raw, .. } => {
            let is_new = raw.attrs().optional_string("type").as_deref() == Some("new");
            let own = match by {
                Some(by) if !is_new && !is_own(db, by)? => own(db)?,
                _ => None,
            };
            if let Some(own) = own {
                let by_link = raw.attrs().optional_string("reason").as_deref() == Some("invite");
                return Ok(came(by, vec![own], by_link));
            }
            ServiceEvent::Created {
                title: String::new(),
            }
        }
        _ => return Ok(Vec::new()),
    };
    Ok(vec![(by.cloned(), event)])
}

/// Whether a notice brings this account into the group: one just made, or
/// one it was added to (told as `Create` too; `Add` is for those in it).
fn brings(db: &Db<'_>, action: &GroupNotificationAction) -> rusqlite::Result<bool> {
    match action {
        GroupNotificationAction::Create { .. } => Ok(true),
        GroupNotificationAction::Add { participants, .. } => {
            for one in participants {
                if is_own(db, &one.jid)? {
                    return Ok(true);
                }
            }
            Ok(false)
        }
        _ => Ok(false),
    }
}

/// Keeps the name a group is brought with.
fn name_group(db: &Db<'_>, chat: &str, raw: &Node) -> rusqlite::Result<()> {
    let group = raw.get_optional_child("group");
    let Some(title) = group.and_then(|group| group.attrs().optional_string("subject")) else {
        return Ok(());
    };
    let (mut row, _) = db.ensure_chat(chat, ChatKind::Group)?;
    if !title.is_empty() && row.title != title {
        row.title = title.into_owned();
        db.put_chat(&row)?;
    }
    Ok(())
}

/// Tells a group's notice in its chat; answers whether it brought this
/// account in, as the group's name may not be in it then. One of a group that is
/// not in the chat list (left, deleted) is nothing, unless it brings this
/// account in.
pub(crate) fn on_group(inner: &Arc<Inner>, update: &GroupUpdate) -> Result<bool, Error> {
    let (updates, brought) = inner
        .store
        .write(|db| {
            let chat = ids::bare(&update.group_jid).to_string();
            let by = update.participant.as_ref();
            if let (Some(by), Some(number)) = (by, &update.participant_pn) {
                crate::live::learn_alias(db, by, number)?;
            }
            let brought = brings(db, &update.action)?;
            if db.chat(&chat)?.is_none() {
                if !brought {
                    return Ok((Vec::new(), false));
                }
                db.ensure_chat(&chat, ChatKind::Group)?;
            }
            if let GroupNotificationAction::Create { raw, .. } = &*update.action {
                name_group(db, &chat, raw)?;
            }
            crate::communities::learn(db, &chat, &update.action)?;
            let ts = update.timestamp.as_secs();
            let notice = update
                .notification_id
                .clone()
                .unwrap_or_else(|| ts.to_string());
            let mut updates = Vec::new();
            for (n, (by, event)) in of_notice(db, by, &update.action)?.into_iter().enumerate() {
                let line = Line {
                    id: format!("group:{notice}:{}:{n}", update.action_index),
                    by,
                    ts,
                    event,
                };
                updates.extend(told(db, &chat, ChatKind::Group, &line)?);
            }
            updates.extend(crate::rooms::learn(db, &chat, &update.action)?);
            Ok((updates, brought))
        })
        .map_err(store_error)?;
    for update in updates {
        inner.emit(update);
    }
    Ok(brought)
}

/// A group's picture changed; a person's is not told.
pub(crate) fn on_picture(inner: &Arc<Inner>, update: &PictureUpdate) -> Result<(), Error> {
    let updates = inner
        .store
        .write(|db| {
            let chat = ids::bare(&update.jid).to_string();
            if db
                .chat(&chat)?
                .is_none_or(|chat| chat.kind != ChatKind::Group)
            {
                return Ok(Vec::new());
            }
            let ts = update.timestamp.as_secs();
            let line = Line {
                id: format!("photo:{ts}"),
                by: update.author.clone(),
                ts,
                event: if update.removed {
                    ServiceEvent::PhotoRemoved
                } else {
                    ServiceEvent::PhotoChanged
                },
            };
            told(db, &chat, ChatKind::Group, &line)
        })
        .map_err(store_error)?;
    for update in updates {
        inner.emit(update);
    }
    Ok(())
}

/// Keeps a line and answers what the page hears of it. An old one (the
/// phone's call log at linking) is only there when the chat is read.
pub(crate) fn told(
    db: &Db<'_>,
    chat: &str,
    kind: ChatKind,
    line: &Line,
) -> rusqlite::Result<Vec<Update>> {
    let Some(row) = put(db, chat, kind, line)? else {
        return Ok(Vec::new());
    };
    let mut updates = Vec::new();
    if db.last_message(chat)?.is_some_and(|last| last.id == row.id) {
        updates.push(Update::Message {
            message: Box::new(view::message(db, &row, kind)?),
        });
    }
    if loud(&line.event) {
        updates.extend(chat_update(db, chat)?);
    }
    Ok(updates)
}

/// What an offer said of a call, until it ends.
#[derive(Debug, Clone, Default)]
struct Offer {
    group: Option<Jid>,
    video: bool,
}

/// The calls that ring, by id.
#[derive(Default)]
pub(crate) struct Calls(Mutex<HashMap<String, Offer>>);

impl Calls {
    pub(crate) fn heard(&self, action: &CallAction) {
        let (id, offer) = match action {
            CallAction::Offer {
                call_id,
                is_video,
                group_jid,
                ..
            } => (
                call_id,
                Offer {
                    group: group_jid.clone(),
                    video: *is_video,
                },
            ),
            _ => return,
        };
        let mut calls = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if calls.len() >= OFFERS {
            calls.clear();
        }
        calls.insert(id.clone(), offer);
    }

    fn ended(&self, id: &str) -> Offer {
        let mut calls = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        calls.remove(id).unwrap_or_default()
    }
}

/// A call as it is told.
struct Call<'a> {
    id: &'a str,
    /// The person or group it was with.
    chat: &'a Jid,
    by: &'a Jid,
    ts: i64,
    event: ServiceEvent,
}

fn on_call(inner: &Arc<Inner>, call: Call<'_>) -> Result<(), Error> {
    let Some(kind) = ids::chat_kind(call.chat, &inner.own().jids())
        .filter(|kind| matches!(kind, ChatKind::Dialog | ChatKind::Group))
    else {
        return Ok(());
    };
    let updates = inner
        .store
        .write(|db| {
            let chat = view::chat_key(db, call.chat)?;
            db.ensure_chat(&chat, kind)?;
            let line = Line {
                id: format!("call:{}", call.id),
                by: Some(call.by.clone()),
                ts: call.ts,
                event: call.event,
            };
            told(db, &chat, kind, &line)
        })
        .map_err(store_error)?;
    for update in updates {
        inner.emit(update);
    }
    Ok(())
}

/// Nobody answered a call to this account.
pub(crate) fn on_missed(inner: &Arc<Inner>, from: &Jid, id: &str, ts: i64) -> Result<(), Error> {
    let offer = inner.calls.ended(id);
    on_call(
        inner,
        Call {
            id,
            chat: offer.group.as_ref().unwrap_or(from),
            by: from,
            ts,
            event: ServiceEvent::Call {
                missed: true,
                video: offer.video,
                seconds: 0,
            },
        },
    )
}

/// Another of this account's devices took a call, or declined it.
pub(crate) fn on_elsewhere(
    inner: &Arc<Inner>,
    from: &Jid,
    id: &str,
    ts: i64,
    outcome: ElsewhereOutcome,
) -> Result<(), Error> {
    let offer = inner.calls.ended(id);
    let event = match outcome {
        ElsewhereOutcome::Rejected => ServiceEvent::Note {
            text: "Declined call".into(),
        },
        _ => ServiceEvent::Call {
            missed: false,
            video: offer.video,
            seconds: 0,
        },
    };
    on_call(
        inner,
        Call {
            id,
            chat: offer.group.as_ref().unwrap_or(from),
            by: from,
            ts,
            event,
        },
    )
}

/// How a call of the phone's log ended; `None` for one that is no line (not
/// yet, or not any more).
fn of_record(record: &wa::CallLogRecord, from_me: bool) -> Option<ServiceEvent> {
    use wa::call_log_record::CallResult;
    let taken = match record.call_result? {
        CallResult::CONNECTED | CallResult::ACCEPTEDELSEWHERE => true,
        CallResult::REJECTED if !from_me => {
            return Some(ServiceEvent::Note {
                text: "Declined call".into(),
            })
        }
        CallResult::REJECTED
        | CallResult::CANCELLED
        | CallResult::MISSED
        | CallResult::UNAVAILABLE
        | CallResult::FAILED
        | CallResult::ABANDONED => false,
        _ => return None,
    };
    Some(ServiceEvent::Call {
        missed: !taken,
        video: record.is_video.unwrap_or(false),
        seconds: record
            .duration
            .filter(|_| taken)
            .and_then(|seconds| i32::try_from(seconds).ok())
            .unwrap_or(0),
    })
}

/// A call of the phone's log: also those this device heard nothing of.
pub(crate) fn on_logged(
    inner: &Arc<Inner>,
    creator: &Jid,
    id: &str,
    from_me: bool,
    record: &wa::CallLogRecord,
) -> Result<(), Error> {
    let Some(event) = of_record(record, from_me) else {
        return Ok(());
    };
    let Some(ts) = record.start_time.map(timers::seconds).filter(|ts| *ts > 0) else {
        return Ok(());
    };
    let own = inner.own();
    let group = record.group_jid.as_deref().and_then(ids::parse);
    let other = || {
        record
            .participants
            .iter()
            .filter_map(|one| one.user_jid.as_deref().and_then(ids::parse))
            .find(|jid| {
                !own.jids()
                    .iter()
                    .any(|own| ids::bare(own) == ids::bare(jid))
            })
    };
    let chat = match group {
        Some(group) => group,
        None if !from_me => creator.clone(),
        None => match other() {
            Some(other) => other,
            None => return Ok(()),
        },
    };
    on_call(
        inner,
        Call {
            id,
            chat: &chat,
            by: creator,
            ts,
            event,
        },
    )
}

/// The JIDs of a stub's parameters: as they are, or within JSON.
fn jids(parameters: &[String]) -> Vec<Jid> {
    parameters
        .iter()
        .filter_map(|text| {
            if !text.starts_with('{') {
                return ids::parse(text);
            }
            let said: whatsapp_rust::serde_json::Value =
                whatsapp_rust::serde_json::from_str(text).ok()?;
            ["id", "jid", "lid", "phoneNumber"]
                .iter()
                .find_map(|key| said.get(key)?.as_str().and_then(ids::parse))
        })
        .collect()
}

/// The lines of a message without content in the phone's history.
pub(crate) fn of_stub(
    db: &Db<'_>,
    info: &wa::WebMessageInfo,
    by: Option<&Jid>,
) -> rusqlite::Result<Vec<(Option<Jid>, ServiceEvent)>> {
    use wa::web_message_info::StubType as Stub;
    let Some(stub) = info.message_stub_type else {
        return Ok(Vec::new());
    };
    let words = &info.message_stub_parameters;
    let first = words.first().cloned().unwrap_or_default();
    let call = |video| ServiceEvent::Call {
        missed: true,
        video,
        seconds: 0,
    };
    let on = first == "on";
    let event = match stub {
        Stub::GROUP_CREATE => ServiceEvent::Created { title: first },
        Stub::GROUP_CHANGE_SUBJECT => ServiceEvent::Renamed { title: first },
        Stub::GROUP_CHANGE_ICON if words.is_empty() => ServiceEvent::PhotoRemoved,
        Stub::GROUP_CHANGE_ICON => ServiceEvent::PhotoChanged,
        Stub::GROUP_CHANGE_INVITE_LINK => did("reset the invite link"),
        Stub::GROUP_CHANGE_DESCRIPTION => did("changed the group description"),
        Stub::GROUP_CHANGE_RESTRICT if on => did("let only admins change the group"),
        Stub::GROUP_CHANGE_RESTRICT => did("let everyone change the group"),
        Stub::GROUP_CHANGE_ANNOUNCE if on => did("let only admins write"),
        Stub::GROUP_CHANGE_ANNOUNCE => did("let everyone write"),
        Stub::GROUP_PARTICIPANT_ADD => return Ok(came(by, jids(words), false)),
        Stub::GROUP_PARTICIPANT_INVITE
        | Stub::GROUP_PARTICIPANT_ACCEPT
        | Stub::GROUP_PARTICIPANT_LINKED_GROUP_JOIN => return Ok(came(by, jids(words), true)),
        Stub::GROUP_PARTICIPANT_REMOVE | Stub::GROUP_PARTICIPANT_LEAVE => {
            return Ok(went(by, jids(words)))
        }
        Stub::GROUP_PARTICIPANT_PROMOTE => {
            did(format!("made {} an admin", named(db, &jids(words))?))
        }
        Stub::GROUP_PARTICIPANT_DEMOTE => did(format!(
            "made {} no longer an admin",
            named(db, &jids(words))?
        )),
        Stub::CHANGE_EPHEMERAL_SETTING => ServiceEvent::Timer {
            seconds: first.parse().unwrap_or(0),
        },
        Stub::CALL_MISSED_VOICE
        | Stub::CALL_MISSED_GROUP_VOICE
        | Stub::SILENCED_UNKNOWN_CALLER_AUDIO => call(false),
        Stub::CALL_MISSED_VIDEO
        | Stub::CALL_MISSED_GROUP_VIDEO
        | Stub::SILENCED_UNKNOWN_CALLER_VIDEO => call(true),
        _ => return Ok(Vec::new()),
    };
    Ok(vec![(by.cloned(), event)])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;
    use whatsapp_rust::wacore_binary::builder::NodeBuilder;

    const GROUP: &str = "120363@g.us";
    const ANN: &str = "15550001111@s.whatsapp.net";
    const BOB: &str = "15550002222@s.whatsapp.net";
    const ME: &str = "15559990000@s.whatsapp.net";

    fn jid(id: &str) -> Jid {
        ids::parse(id).unwrap()
    }

    fn with<T>(work: impl FnOnce(&Db<'_>) -> rusqlite::Result<T>) -> T {
        Store::memory()
            .write(|db| {
                db.set_meta("account", ME)?;
                db.set_push_name(ANN, "Ann")?;
                db.set_push_name(BOB, "Bob")?;
                db.ensure_chat(GROUP, ChatKind::Group)?;
                db.ensure_chat(ANN, ChatKind::Dialog)?;
                work(db)
            })
            .unwrap()
    }

    fn say(db: &Db<'_>, chat: &str, n: i64, by: &str, event: ServiceEvent) -> String {
        let kind = db.chat(chat).unwrap().unwrap().kind;
        let line = Line {
            id: format!("l{n}"),
            by: Some(jid(by)),
            ts: n * 100,
            event,
        };
        let row = put(db, chat, kind, &line).unwrap().unwrap();
        view::message(db, &row, kind).unwrap().text
    }

    #[test]
    fn who_came_and_went_is_told_by_name() {
        with(|db| {
            let line = |by: Option<&str>, who: &[&str], came_in: bool| {
                let by = by.map(jid);
                let who = who.iter().map(|one| jid(one)).collect();
                if came_in {
                    came(by.as_ref(), who, false)
                } else {
                    went(by.as_ref(), who)
                }
            };
            let mut n = 0;
            let mut told = |lines: Vec<(Option<Jid>, ServiceEvent)>| {
                let [(by, event)] = <[_; 1]>::try_from(lines).unwrap();
                n += 1;
                say(db, GROUP, n, &by.unwrap().to_string(), event)
            };
            assert_eq!(told(line(Some(ANN), &[ANN], true)), "Ann joined");
            assert_eq!(told(line(None, &[ANN], true)), "Ann joined");
            assert_eq!(
                told(line(Some(ANN), &[BOB, ME], true)),
                "Ann added Bob and you"
            );
            assert_eq!(told(line(Some(ANN), &[ANN], false)), "Ann left");
            assert_eq!(told(line(Some(ME), &[BOB], false)), "You removed Bob");
            Ok(())
        });
    }

    #[test]
    fn a_group_one_is_added_to_has_its_name_and_says_who_added() {
        with(|db| {
            let create = |kind: Option<&'static str>| {
                let group = NodeBuilder::new("group").attr("subject", "Supper").build();
                let mut raw = NodeBuilder::new("create");
                if let Some(kind) = kind {
                    raw = raw.attr("type", kind);
                }
                raw.children([group]).build()
            };
            name_group(db, GROUP, &create(None))?;
            assert_eq!(db.chat(GROUP)?.unwrap().title, "Supper");
            let lines = |by: &str, kind| {
                let action = GroupNotificationAction::create().raw(create(kind)).build();
                of_notice(db, Some(&jid(by)), &action)
            };
            let one = |mut lines: Vec<(Option<Jid>, ServiceEvent)>| lines.remove(0).1;
            assert!(matches!(one(lines(ANN, None)?), ServiceEvent::Added { .. }));
            assert!(matches!(
                one(lines(ANN, Some("new"))?),
                ServiceEvent::Created { .. }
            ));
            assert!(matches!(
                one(lines(ME, None)?),
                ServiceEvent::Created { .. }
            ));
            Ok(())
        });
    }

    #[test]
    fn being_added_brings_this_account_in_and_others_do_not() {
        with(|db| {
            let add = |who: &str| {
                let one = GroupParticipantInfo::builder().jid(jid(who)).build();
                GroupNotificationAction::add()
                    .participants(vec![one])
                    .build()
            };
            assert!(brings(db, &add(ME))?);
            assert!(!brings(db, &add(ANN))?);
            assert!(!brings(db, &GroupNotificationAction::Announce)?);
            Ok(())
        });
    }

    #[test]
    fn a_groups_lines_do_not_move_it_and_a_call_does() {
        with(|db| {
            say(db, GROUP, 3, ANN, ServiceEvent::Joined);
            let group = db.chat(GROUP)?.unwrap();
            assert_eq!(group.last_ts, 0);
            assert_eq!(view::chat(db, &group)?.text, "");
            let call = ServiceEvent::Call {
                missed: true,
                video: false,
                seconds: 0,
            };
            say(db, ANN, 4, ANN, call);
            let dialog = db.chat(ANN)?.unwrap();
            assert_eq!((dialog.last_ts, dialog.unread), (400, 0));
            assert_eq!(view::chat(db, &dialog)?.text, "Missed call");
            // Nothing of it is a message of theirs.
            assert!(!db.answered(ANN)? || db.oldest_message(ANN)?.is_none());
            assert!(db.newest_incoming(ANN, 5)?.is_empty());
            Ok(())
        });
    }

    #[test]
    fn a_call_told_twice_is_one_line() {
        with(|db| {
            let line = |id: &str, ts, missed, seconds| Line {
                id: id.into(),
                by: Some(jid(ANN)),
                ts,
                event: ServiceEvent::Call {
                    missed,
                    video: false,
                    seconds,
                },
            };
            let put = |line: Line| put(db, ANN, ChatKind::Dialog, &line);
            assert!(put(line("call:1", 100, false, 0))?.is_some());
            assert!(put(line("call:1", 100, false, 0))?.is_none());
            // The phone's log knows how long it was.
            let row = put(line("log", 98, false, 125))?.unwrap();
            assert_eq!(row.id, "call:1");
            let shown = view::message(db, &row, ChatKind::Dialog)?;
            assert_eq!(shown.text, "Incoming call, 2 minutes");
            assert_eq!(db.page(ANN, None, 9)?.len(), 1);
            assert!(put(line("call:2", 300, true, 0))?.is_some());
            assert_eq!(db.page(ANN, None, 9)?.len(), 2);
            Ok(())
        });
    }

    #[test]
    fn the_history_has_lines_too() {
        use wa::web_message_info::StubType as Stub;
        with(|db| {
            let stub = |kind, words: &[&str]| {
                let mut info = wa::WebMessageInfo::default();
                info.message_stub_type = Some(kind);
                info.message_stub_parameters = words.iter().map(|word| (*word).into()).collect();
                of_stub(db, &info, Some(&jid(ANN)))
            };
            let by = Some(jid(ANN));
            assert_eq!(
                stub(Stub::GROUP_CHANGE_SUBJECT, &["Trip"])?,
                [(
                    by.clone(),
                    ServiceEvent::Renamed {
                        title: "Trip".into()
                    }
                )]
            );
            let added = stub(
                Stub::GROUP_PARTICIPANT_ADD,
                &[r#"{"id":"15550002222@s.whatsapp.net","phoneNumber":""}"#],
            )?;
            assert!(matches!(&added[0].1, ServiceEvent::Added { who } if who[0].id == BOB));
            assert!(stub(Stub::E2E_ENCRYPTED, &[])?.is_empty());
            assert_eq!(
                stub(Stub::CHANGE_EPHEMERAL_SETTING, &["86400"])?,
                [(by, ServiceEvent::Timer { seconds: 86_400 })]
            );
            Ok(())
        });
    }

    #[test]
    fn the_phones_log_says_how_a_call_ended() {
        use wa::call_log_record::CallResult;
        let ended = |result, from_me| {
            let mut record = wa::CallLogRecord::default();
            record.call_result = Some(result);
            record.duration = Some(61);
            of_record(&record, from_me)
        };
        let call = |missed, seconds| {
            Some(ServiceEvent::Call {
                missed,
                video: false,
                seconds,
            })
        };
        assert_eq!(ended(CallResult::CONNECTED, false), call(false, 61));
        assert_eq!(ended(CallResult::MISSED, false), call(true, 0));
        assert_eq!(ended(CallResult::REJECTED, true), call(true, 0));
        assert_eq!(ended(CallResult::UPCOMING, false), None);
    }
}
