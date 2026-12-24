//! Looking after a group: who is in it and what they are there, its name,
//! who may write and change it, and its invite link.
//!
//! A WhatsApp group has its maker, admins, and members; an admin may do
//! everything. Three things can be kept for admins: writing
//! (`announcement`), changing the name, picture and description (`locked`),
//! and adding people (`member_add_mode`). Nobody is limited or kept out by
//! name: someone removed may come back by the link.
//!
//! A group has one invite link. Making another ends it. Whether an admin
//! lets in each one who comes by it is a setting of the group
//! (`membership_approval_mode`), not of the link.
//!
//! What this account may write is known before a chat is opened only once
//! WhatsApp told of the group: `room` in the store keeps whether only admins
//! write in it and what this account is there, from the group's own answer
//! and from the notices that change it ([`learn`]).

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use crm_chat_core as core;
use crm_chat_core::{
    AdminRight, Closed, EditRule, GroupRules, InviteInfo, InviteLink, JoinAsk, Joined, LinkRules,
    LinkTarget, MemberFilter, MemberRight, MemberRole, Membership, Role, Roster, WriteRule,
};
use whatsapp_rust::prelude::{Client, Jid};
use whatsapp_rust::wacore::stanza::groups::GroupNotificationAction;
use whatsapp_rust::wacore_binary::Node;
use whatsapp_rust::waproto::protobuf::MessageField;
use whatsapp_rust::waproto::whatsapp as wa;
use whatsapp_rust::{
    GroupError, GroupSubject, IqError, JoinGroupResult, MemberAddMode, MembershipApprovalMode,
    ParticipantChangeResponse,
};

use crate::bio::{Group, Member};
use crate::live::chat_update;
use crate::page::{local, preview, Accounts};
use crate::people::{person, Someone};
use crate::service::is_own;
use crate::session::{store_error, Inner};
use crate::store::Db;
use crate::{channels, ids, view, wa_error, ChatKind, Error, Update, WhatsApp};

/// Where WhatsApp's links lead.
pub(crate) const HOSTS: &[&str] = &[
    "chat.whatsapp.com",
    "wa.me",
    "api.whatsapp.com",
    "whatsapp.com/channel",
    "www.whatsapp.com/channel",
    "whatsapp:",
];

/// What a WhatsApp group can keep for its admins.
const CHOICES: [MemberRight; 3] = [
    MemberRight::Text,
    MemberRight::Invite,
    MemberRight::ChangeInfo,
];

/// What an admin of a group may do: all there is.
const ADMIN: [AdminRight; 6] = [
    AdminRight::ChangeInfo,
    AdminRight::DeleteMessages,
    AdminRight::Invite,
    AdminRight::Ban,
    AdminRight::Pin,
    AdminRight::AddAdmins,
];

/// What this account is in a group, as the store keeps it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    /// WhatsApp has not said yet.
    Unknown,
    Member,
    Admin,
    /// Gone from it, or taken out.
    Out,
}

/// Why this account cannot write in a group, or that it can.
pub(crate) fn closed(quiet: bool, place: Place) -> Option<Closed> {
    match place {
        Place::Out => Some(Closed::NotMember),
        Place::Member if quiet => Some(Closed::AdminsOnly),
        Place::Unknown | Place::Member | Place::Admin => None,
    }
}

/// The same for any chat: in a channel only its admins write.
pub(crate) fn closed_in(chat: &str, quiet: bool, place: Place) -> Option<Closed> {
    if channels::is(chat) {
        (place != Place::Admin).then_some(Closed::AdminsOnly)
    } else {
        closed(quiet, place)
    }
}

/// Said when a message is not even tried.
pub(crate) fn refusal(why: Closed) -> Error {
    Error::Unsupported(
        match why {
            Closed::NotMember => "You are no longer in this group",
            _ => "Only admins can write here",
        }
        .into(),
    )
}

/// Keeps what a group's notice changes of what this account may write in
/// it; answers what the page hears of that.
pub(crate) fn learn(
    db: &Db<'_>,
    chat: &str,
    action: &GroupNotificationAction,
) -> rusqlite::Result<Vec<Update>> {
    use GroupNotificationAction as Action;
    let (quiet, place) = db.room(chat)?;
    let (people, new) = match action {
        Action::Announce => return keep(db, chat, true, place),
        Action::NotAnnounce => return keep(db, chat, false, place),
        Action::Add { participants, .. } => (participants, Place::Member),
        Action::Demote { participants, .. } => (participants, Place::Member),
        Action::Promote { participants, .. } => (participants, Place::Admin),
        // A group just made, or one this account was added to: the group as
        // it is.
        Action::Create { raw, .. } => {
            let Some(group) = raw.get_optional_child("group") else {
                return keep(db, chat, quiet, Place::Member);
            };
            let quiet = group.get_optional_child("announcement").is_some();
            return keep(db, chat, quiet, own_place_in(db, group)?);
        }
        Action::Remove { participants, .. } => (participants, Place::Out),
        _ => return Ok(Vec::new()),
    };
    for one in people {
        if is_own(db, &one.jid)? {
            return keep(db, chat, quiet, new);
        }
    }
    Ok(Vec::new())
}

/// What this account is in a group it was brought into.
fn own_place_in(db: &Db<'_>, group: &Node) -> rusqlite::Result<Place> {
    for one in group.get_children_by_tag("participant") {
        for key in ["jid", "phone_number", "lid"] {
            let Some(jid) = one.attrs().optional_jid(key) else {
                continue;
            };
            if is_own(db, &jid)? {
                let kind = one.attrs().optional_string("type");
                return Ok(match kind.as_deref() {
                    Some("admin" | "superadmin") => Place::Admin,
                    _ => Place::Member,
                });
            }
        }
    }
    Ok(Place::Member)
}

/// WhatsApp did not tell of a group: this account is not in it any more, or
/// something else went wrong.
pub(crate) fn unknown(inner: &Inner, group: &Jid, error: &GroupError) -> Result<(), Error> {
    if matches!(code_of(error), Some(403 | 404)) {
        inner.place_room(group, |(quiet, _)| (quiet, Place::Out))?;
    }
    Ok(())
}

pub(crate) fn keep(
    db: &Db<'_>,
    chat: &str,
    quiet: bool,
    place: Place,
) -> rusqlite::Result<Vec<Update>> {
    let (was_quiet, was) = db.room(chat)?;
    db.set_room(chat, quiet, place)?;
    if closed_in(chat, was_quiet, was) == closed_in(chat, quiet, place) {
        return Ok(Vec::new());
    }
    let mut updates: Vec<Update> = chat_update(db, chat)?.into_iter().collect();
    updates.push(Update::Rules {
        chat_id: chat.to_owned(),
    });
    Ok(updates)
}

/// The code of a link into a group.
fn invite_code(url: &str) -> Option<String> {
    let rest = match url.trim().split_once("://") {
        Some(("http" | "https", rest)) => rest,
        Some(("whatsapp", rest)) => {
            let code = rest.strip_prefix("chat")?.trim_start_matches('/');
            return query(code, "code").filter(|code| is_code(code));
        }
        Some(_) => return None,
        None => url.trim(),
    };
    let rest = rest.strip_prefix("chat.whatsapp.com/")?;
    let rest = rest.strip_prefix("invite/").unwrap_or(rest);
    let code = rest.split(['/', '?', '#']).next().unwrap_or_default();
    is_code(code).then(|| code.to_owned())
}

fn is_code(code: &str) -> bool {
    code.len() >= 8 && code.chars().all(|c| c.is_ascii_alphanumeric())
}

/// The number of a link to a chat with someone.
fn number_of(url: &str) -> Option<String> {
    let url = url.trim();
    let rest = match url.split_once("://") {
        Some(("http" | "https", rest)) => rest,
        Some(("whatsapp", rest)) => {
            let asked = rest.strip_prefix("send")?.trim_start_matches('/');
            return query(asked, "phone").and_then(digits);
        }
        Some(_) => return None,
        None => url,
    };
    if let Some(path) = rest.strip_prefix("wa.me/") {
        return digits(path.split(['/', '?', '#']).next()?.to_owned());
    }
    let asked = rest.strip_prefix("api.whatsapp.com/send")?;
    query(asked.trim_start_matches('/'), "phone").and_then(digits)
}

fn digits(text: String) -> Option<String> {
    let number = text.strip_prefix("%2B").unwrap_or(&text);
    let number = number.trim_start_matches('+');
    let known = (5..=15).contains(&number.len()) && number.chars().all(|c| c.is_ascii_digit());
    known.then(|| number.to_owned())
}

/// A value of `?name=value&…`.
fn query(text: &str, name: &str) -> Option<String> {
    let asked = text.strip_prefix('?')?;
    let asked = asked.split('#').next()?;
    asked.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=')?;
        (key == name).then(|| value.to_owned())
    })
}

/// The server's number for why it refused.
fn code_of(error: &GroupError) -> Option<u16> {
    match error {
        GroupError::Iq(IqError::ServerError { code, .. }) => Some(*code),
        _ => None,
    }
}

/// Why a link opens nothing, or let nobody in.
fn link_error(error: &GroupError) -> Error {
    match code_of(error) {
        Some(404 | 406 | 410) => {
            Error::Unsupported("This invite link is broken or has expired.".into())
        }
        Some(401 | 403) => Error::Unsupported(
            "You were removed from this group: an admin has to add you again.".into(),
        ),
        _ => wa_error(error),
    }
}

fn admin_error(error: GroupError) -> Error {
    match code_of(&error) {
        Some(401 | 403) => Error::Unsupported("Only the group's admins can do this".into()),
        _ => wa_error(error),
    }
}

/// The invites WhatsApp gave for those who could not be added: by group and
/// person, the code and when it ends (Unix seconds).
#[derive(Default)]
pub(crate) struct Invites(Mutex<HashMap<(String, String), (String, i64)>>);

impl Invites {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<(String, String), (String, i64)>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Keeps what came with a refusal to add `who`.
    fn learn(&self, group: &Jid, who: &Jid, answers: &[ParticipantChangeResponse]) {
        let given = answers.iter().find_map(|one| one.add_request.as_ref());
        if let Some(given) = given {
            let ends = i64::try_from(given.expiration).unwrap_or(i64::MAX);
            self.lock()
                .insert(place_of(group, who), (given.code.clone(), ends));
        }
    }

    fn of(&self, group: &Jid, who: &Jid, now: i64) -> Option<(String, i64)> {
        let found = self.lock().get(&place_of(group, who)).cloned();
        found.filter(|(_, ends)| *ends == 0 || *ends > now)
    }
}

fn place_of(group: &Jid, who: &Jid) -> (String, String) {
    (ids::bare(group).to_string(), ids::bare(who).to_string())
}

/// The message that invites someone to a group.
fn inviting(group: &Jid, name: String, (code, ends): (String, i64)) -> wa::Message {
    let mut invite = wa::message::GroupInviteMessage::default();
    invite.group_jid = Some(ids::bare(group).to_string());
    invite.invite_code = Some(code);
    invite.invite_expiration = Some(ends);
    invite.group_name = Some(name);
    invite.caption = Some("Invitation to join my WhatsApp group".into());
    let mut message = wa::Message::default();
    message.group_invite_message = MessageField::some(invite);
    message
}

/// An answer about each of the people: the first that says no.
fn taken(answers: &[ParticipantChangeResponse]) -> Result<(), Error> {
    let refused = answers.iter().find(|answer| !answer.is_ok());
    let Some(refused) = refused else {
        return Ok(());
    };
    let why = refused.error.as_deref().unwrap_or("refused");
    Err(Error::Unsupported(
        match why {
            // They let only some people add them: the phone offers to send
            // them an invite instead.
            "403" => "They choose who may add them to groups. Send them an invite.",
            "408" => "They left this group a short time ago. Send them the invite link.",
            "409" => return Ok(()),
            "404" => "They are not in this group",
            _ => return Err(wa_error(format!("the group did not take it: {why}"))),
        }
        .into(),
    ))
}

fn role_of(role: MemberRole) -> Role {
    match role {
        MemberRole::Owner => Role::Owner,
        MemberRole::Admin => Role::Admin {
            rights: ADMIN.to_vec(),
        },
        MemberRole::Member => Role::Member,
    }
}

impl Inner {
    pub(crate) fn own_place(&self, group: &Group) -> Option<MemberRole> {
        let own = self.own();
        let own: Vec<Jid> = own.jids().into_iter().map(ids::bare).collect();
        let is_own = |jid: &Jid| own.contains(&ids::bare(jid));
        let me = |one: &&Member| is_own(&one.jid) || is_own(&one.in_group);
        group.members.iter().find(me).map(|one| one.role)
    }

    /// Keeps what WhatsApp said of a group, as far as it says what this
    /// account may write there.
    pub(crate) fn know_room(&self, group: &Jid, known: &Group) -> Result<(), Error> {
        let place = match self.own_place(known) {
            None => Place::Out,
            Some(MemberRole::Member) => Place::Member,
            Some(MemberRole::Admin | MemberRole::Owner) => Place::Admin,
        };
        self.place_room(group, |_| (known.quiet, place))
    }

    pub(crate) fn place_room(
        &self,
        group: &Jid,
        change: impl FnOnce((bool, Place)) -> (bool, Place),
    ) -> Result<(), Error> {
        let chat = ids::bare(group).to_string();
        let updates = self
            .store
            .write(|db| {
                if db.chat(&chat)?.is_none() {
                    return Ok(Vec::new());
                }
                let (quiet, place) = change(db.room(&chat)?);
                keep(db, &chat, quiet, place)
            })
            .map_err(store_error)?;
        for update in updates {
            self.emit(update);
        }
        Ok(())
    }
}

impl WhatsApp {
    /// How the group knows someone: `user` is either of their addresses.
    async fn seat(&self, group: &Jid, user: &str) -> Result<Member, Error> {
        let asked = ids::parse(user).map(|jid| ids::bare(&jid));
        let found = self.group(group).await?.members.into_iter().find(|one| {
            let known = [Some(ids::bare(&one.jid)), Some(ids::bare(&one.in_group))];
            asked.is_some() && known.contains(&asked)
        });
        found.ok_or_else(|| Error::Unsupported("They are not in this group".into()))
    }

    /// What this account may write in a chat. A group is asked about when
    /// it was not lately.
    async fn write_rule(&self, chat_id: &str) -> Result<WriteRule, Error> {
        let jid = crate::parse_chat(chat_id)?;
        if ids::is_group(&jid) {
            if let Err(error) = self.group(&jid).await {
                log::warn!("whatsapp: who may write in a group: {error}");
            }
        }
        if channels::is(chat_id) {
            if let Err(error) = self.look_into(chat_id).await {
                log::warn!("whatsapp: who may write in a channel: {error}");
            }
        }
        let closed = self
            .inner
            .store
            .read(|db| db.room(chat_id))
            .map(|(quiet, place)| closed_in(chat_id, quiet, place))
            .map_err(store_error)?;
        Ok(match closed {
            None if channels::is(chat_id) => channels::admin_rule(),
            Some(Closed::AdminsOnly) => WriteRule::of(&MemberRight::SENDING, &[]),
            closed => WriteRule {
                closed,
                ..WriteRule::default()
            },
        })
    }

    async fn set_role(&self, group: &Jid, user: &str, role: Role) -> Result<(), Error> {
        let client = self.ready_client().await?;
        let groups = client.groups();
        let seat = self.seat(group, user).await;
        let answers = match (role, seat) {
            (Role::Left, seat) => {
                groups
                    .remove_participants(group.clone(), &[seat?.in_group])
                    .await
            }
            (Role::Admin { .. }, seat) => {
                groups
                    .promote_participants(group.clone(), &[seat?.in_group])
                    .await
            }
            (Role::Member, Ok(seat)) if seat.role == MemberRole::Member => return Ok(()),
            (Role::Member, Ok(seat)) => {
                groups
                    .demote_participants(group.clone(), &[seat.in_group])
                    .await
            }
            (Role::Member, Err(_)) => return self.add_member(group, user).await,
            (Role::Owner | Role::Restricted { .. } | Role::Banned { .. }, _) => {
                return Err(Error::Unsupported(
                    "A WhatsApp group has admins and members only".into(),
                ))
            }
        };
        taken(&answers.map_err(admin_error)?)?;
        self.inner.asked_for.forget(group);
        Ok(())
    }

    /// Adds one person. WhatsApp limits accounts that add strangers, so a
    /// limited one is stopped here as with a first message to them.
    async fn add_member(&self, group: &Jid, user: &str) -> Result<(), Error> {
        let who = ids::parse(user).ok_or_else(|| Error::NoChat(user.to_owned()))?;
        self.inner.may_send(Some(user))?;
        let client = self.ready_client().await?;
        let answers = client
            .groups()
            .add_participants(group.clone(), &[ids::bare(&who)])
            .await
            .map_err(admin_error)?;
        let said: Vec<_> = answers
            .iter()
            .map(|answer| answer.error.as_deref().unwrap_or("added"))
            .collect();
        log::info!("whatsapp: adding one person was answered with {said:?}");
        self.inner.asked_for.forget(group);
        self.inner.invites.learn(group, &who, &answers);
        if answers.is_empty() {
            return Err(wa_error("WhatsApp did not say whether they were added"));
        }
        taken(&answers)
    }

    /// Sends one who could not be added the invite WhatsApp gave for them.
    async fn invite_member(&self, group: &Jid, user: &str) -> Result<(), Error> {
        let who = ids::parse(user).ok_or_else(|| Error::NoChat(user.to_owned()))?;
        let given = self.inner.invites.of(group, &who, view::now());
        let given = given.ok_or_else(|| {
            Error::Unsupported(
                "WhatsApp gave no invite for them. Send them the group's invite link.".into(),
            )
        })?;
        let id = ids::bare(group).to_string();
        let name = self
            .inner
            .store
            .read(|db| db.chat(&id))
            .map_err(store_error)?
            .map(|chat| chat.title)
            .unwrap_or_default();
        let chat = ids::bare(&who).to_string();
        self.send(&chat, inviting(group, name, given))
            .await
            .map(|_| ())
    }

    async fn set_title(&self, group: &Jid, title: &str) -> Result<(), Error> {
        let title = title.trim();
        if title.is_empty() {
            return Err(Error::Unsupported("A group needs a name".into()));
        }
        let subject = GroupSubject::new(title).map_err(wa_error)?;
        let client = self.ready_client().await?;
        client
            .groups()
            .set_subject(group.clone(), subject)
            .await
            .map_err(admin_error)?;
        self.inner.asked_for.forget(group);
        self.list_group(group, title).map(|_| ())
    }

    /// The group's row under its name, there from now on if it was not.
    pub(crate) fn list_group(&self, group: &Jid, title: &str) -> Result<crate::Chat, Error> {
        let id = ids::bare(group).to_string();
        let chat = self
            .inner
            .store
            .write(|db| {
                let (mut row, new) = db.ensure_chat(&id, ChatKind::Group)?;
                if !title.is_empty() {
                    title.clone_into(&mut row.title);
                }
                if new {
                    row.last_ts = row.last_ts.max(view::now());
                }
                db.put_chat(&row)?;
                view::chat(db, &row)
            })
            .map_err(store_error)?;
        self.inner.emit(Update::Chat { chat: chat.clone() });
        Ok(chat)
    }

    async fn set_refused(&self, group: &Jid, refused: &[MemberRight]) -> Result<(), Error> {
        let known = self.group(group).await?;
        let client = self.ready_client().await?;
        let groups = client.groups();
        let refuses = |right| refused.contains(&right);
        if refuses(MemberRight::Text) != known.quiet {
            groups
                .set_announce(group.clone(), !known.quiet)
                .await
                .map_err(admin_error)?;
            self.inner
                .place_room(group, |(_, place)| (!known.quiet, place))?;
        }
        if refuses(MemberRight::ChangeInfo) != known.locked {
            groups
                .set_locked(group.clone(), !known.locked)
                .await
                .map_err(admin_error)?;
        }
        if refuses(MemberRight::Invite) != known.admins_add {
            let mode = if known.admins_add {
                MemberAddMode::AllMemberAdd
            } else {
                MemberAddMode::AdminAdd
            };
            groups
                .set_member_add_mode(group.clone(), mode)
                .await
                .map_err(admin_error)?;
        }
        self.inner.asked_for.forget(group);
        Ok(())
    }

    /// The group's link; `anew` ends it and makes another.
    async fn link(&self, group: &Jid, anew: bool) -> Result<String, Error> {
        let client = self.ready_client().await?;
        let link = client.groups().get_invite_link(group.clone(), anew).await;
        let link = link.map_err(admin_error)?;
        // The library answers the address or the bare code.
        Ok(if link.contains("://") {
            link
        } else {
            format!("https://chat.whatsapp.com/{link}")
        })
    }

    async fn asking(&self, group: &Jid) -> Result<Vec<whatsapp_rust::MembershipRequest>, Error> {
        let client = self.ready_client().await?;
        let asked = client.groups().get_membership_requests(group.clone()).await;
        asked.map_err(admin_error)
    }

    async fn the_link(&self, group: &Jid) -> Result<InviteLink, Error> {
        let asks = self.group(group).await?.asks;
        let waiting = if asks {
            self.asking(group).await?.len()
        } else {
            0
        };
        Ok(InviteLink {
            link: self.link(group, false).await?,
            asks,
            waiting: i32::try_from(waiting).unwrap_or(i32::MAX),
            main: true,
            ..InviteLink::default()
        })
    }

    /// Whether an admin lets each one in: all there is to choose.
    async fn rule_link(&self, group: &Jid, rules: &LinkRules) -> Result<InviteLink, Error> {
        if rules.expires != 0 || rules.limit != 0 {
            return Err(Error::Unsupported(
                "A WhatsApp invite link has no end and no limit".into(),
            ));
        }
        if self.group(group).await?.asks != rules.asks {
            let mode = if rules.asks {
                MembershipApprovalMode::On
            } else {
                MembershipApprovalMode::Off
            };
            let client = self.ready_client().await?;
            client
                .groups()
                .set_membership_approval(group.clone(), mode)
                .await
                .map_err(admin_error)?;
            self.inner.asked_for.forget(group);
        }
        self.the_link(group).await
    }

    async fn answer_ask(&self, group: &Jid, user: &str, accept: bool) -> Result<(), Error> {
        let asked = self.asking(group).await?;
        let key = |id: &str| self.inner.store.read(|db| view::person_key(db, id));
        let wanted = key(user).map_err(store_error)?;
        let mut found = None;
        for one in asked {
            let id = ids::bare(&one.jid).to_string();
            if id == user || key(&id).map_err(store_error)? == wanted {
                found = Some(one.jid);
            }
        }
        let who = found.ok_or_else(|| Error::Unsupported("They no longer ask to join".into()))?;
        let client = self.ready_client().await?;
        let groups = client.groups();
        let answers = if accept {
            groups
                .approve_membership_requests(group.clone(), &[who])
                .await
        } else {
            groups
                .reject_membership_requests(group.clone(), &[who])
                .await
        };
        self.inner.asked_for.forget(group);
        taken(&answers.map_err(admin_error)?)
    }

    /// What an invite link leads to. Asking joins nothing and tells nobody.
    async fn invite(&self, url: &str, code: &str) -> Result<(InviteInfo, Option<Jid>), Error> {
        let client: std::sync::Arc<Client> = self.ready_client().await?;
        let found = client.groups().get_invite_info(code).await;
        let found = found.map_err(|error| link_error(&error))?;
        let own = self.inner.own();
        let own: Vec<Jid> = own.jids().into_iter().map(ids::bare).collect();
        let member = found
            .participants
            .iter()
            .flat_map(|one| std::iter::once(&one.jid).chain(&one.phone_number))
            .any(|jid| own.contains(&ids::bare(jid)));
        let members = found
            .participant_count
            .map_or(found.participants.len(), |count| count as usize);
        let info = InviteInfo {
            link: url.trim().to_owned(),
            title: found.subject.unwrap_or_default(),
            kind: core::ChatKind::Group,
            description: found.description.unwrap_or_default(),
            members: i32::try_from(members).unwrap_or(i32::MAX),
            photo: None,
            mini: None,
            request: found.membership_approval && !member,
            member,
        };
        Ok((info, member.then_some(found.id)))
    }

    /// Takes the invite a group's admin sent in a message. Whether this
    /// account is in the group now; else an admin has to let it in.
    pub(crate) async fn join_invited(
        &self,
        group: &str,
        code: &str,
        ends: i64,
        admin: &str,
        title: &str,
    ) -> Result<bool, Error> {
        let broken = || Error::Unsupported("This invite is broken".into());
        let group = ids::parse(group).filter(ids::is_group).ok_or_else(broken)?;
        let admin = ids::parse(admin).ok_or_else(broken)?;
        let client = self.ready_client().await?;
        let joined = client
            .groups()
            .join_with_invite_v4(&group, code, ends, ids::bare(&admin))
            .await;
        match joined {
            Ok(JoinGroupResult::Joined(group)) => {
                self.inner.asked_for.forget(&group);
                self.list_group(&group, title)?;
                self.inner
                    .place_room(&group, |(quiet, _)| (quiet, Place::Member))?;
                Ok(true)
            }
            Ok(JoinGroupResult::PendingApproval(_)) => Ok(false),
            Err(error) if code_of(&error) == Some(409) => {
                Err(Error::Unsupported("You are in this group already".into()))
            }
            Err(error) => Err(link_error(&error)),
        }
    }

    async fn join(&self, link: &str) -> Result<Option<crate::Chat>, Error> {
        let code = invite_code(link).ok_or_else(|| {
            Error::Unsupported("This invite link is broken or has expired.".into())
        })?;
        // Its name first: joining answers only which group it is.
        let (info, inside) = self.invite(link, &code).await?;
        if let Some(group) = inside {
            return self.list_group(&group, &info.title).map(Some);
        }
        let client = self.ready_client().await?;
        let joined = client.groups().join_with_invite_code(&code).await;
        match joined.map_err(|error| link_error(&error))? {
            JoinGroupResult::Joined(group) => {
                self.inner.asked_for.forget(&group);
                let chat = self.list_group(&group, &info.title)?;
                self.inner
                    .place_room(&group, |(quiet, _)| (quiet, Place::Member))?;
                Ok(Some(chat))
            }
            JoinGroupResult::PendingApproval(_) => Ok(None),
        }
    }
}

impl Accounts {
    /// The group a chat id names, on its account.
    pub(crate) async fn room(
        &self,
        id: &str,
        chat_id: &str,
    ) -> Result<(std::sync::Arc<crate::page::Live>, Jid), String> {
        let group = ids::parse(local(id, chat_id)?).filter(ids::is_group);
        let group = group.ok_or("Only a WhatsApp group has this")?;
        Ok((self.live(id).await?, group))
    }

    pub async fn roster(
        &self,
        id: &str,
        chat_id: &str,
        filter: MemberFilter,
        query: &str,
    ) -> Result<Roster, String> {
        let (live, group) = self.room(id, chat_id).await?;
        let known = live.whatsapp.group(&group).await;
        let known = known.map_err(|error| error.to_string())?;
        let mut people = Vec::new();
        for one in known.members {
            let fits = match filter {
                MemberFilter::All => true,
                MemberFilter::Admins => one.role != MemberRole::Member,
                // WhatsApp has neither.
                MemberFilter::Restricted | MemberFilter::Banned => false,
            };
            if !fits {
                continue;
            }
            let someone = live.whatsapp.member(&one.jid, &one.in_group);
            let someone = someone.map_err(|error| error.to_string())?;
            if matches(&someone, query) {
                people.push((one.role, someone));
            }
        }
        let rank = |role: MemberRole| match role {
            MemberRole::Owner => 0,
            MemberRole::Admin => 1,
            MemberRole::Member => 2,
        };
        people.sort_by_key(|(role, someone)| (rank(*role), someone.name.to_lowercase()));
        let members: Vec<core::Member> = people
            .into_iter()
            .map(|(role, someone)| core::Member {
                user: core::Sender {
                    id: someone.key.clone(),
                    name: someone.name.clone(),
                },
                role: role_of(role),
                tag: String::new(),
                online: false,
                photo: None,
                mini: None,
                own: someone.me,
            })
            .collect();
        Ok(Roster {
            total: i32::try_from(members.len()).unwrap_or(i32::MAX),
            members,
            next: None,
        })
    }

    pub async fn own_role(&self, id: &str, chat_id: &str) -> Result<Role, String> {
        let (live, group) = self.room(id, chat_id).await?;
        let known = live.whatsapp.group(&group).await;
        let known = known.map_err(|error| error.to_string())?;
        Ok(live
            .whatsapp
            .inner
            .own_place(&known)
            .map_or(Role::Left, role_of))
    }

    pub async fn edit_rule(&self, id: &str, chat_id: &str) -> Result<EditRule, String> {
        let chat = local(id, chat_id)?;
        if channels::is(chat) {
            let live = self.live(id).await?;
            let place = live.whatsapp.look_into(chat).await;
            let may = place.map_err(|error| error.to_string())? == Place::Admin;
            return Ok(EditRule {
                title: may,
                description: may,
                public_name: false,
                photo: false,
            });
        }
        let (live, group) = self.room(id, chat_id).await?;
        let known = live.whatsapp.group(&group).await;
        let known = known.map_err(|error| error.to_string())?;
        let may = match live.whatsapp.inner.own_place(&known) {
            Some(MemberRole::Member) => !known.locked,
            Some(MemberRole::Admin | MemberRole::Owner) => true,
            None => false,
        };
        Ok(EditRule {
            title: may,
            description: may,
            public_name: false,
            photo: false,
        })
    }

    pub async fn set_title(&self, id: &str, chat_id: &str, title: &str) -> Result<(), String> {
        let chat = local(id, chat_id)?;
        if channels::is(chat) {
            let live = self.live(id).await?;
            let set = live.whatsapp.change_channel(chat, Some(title), None).await;
            return set.map_err(|error| error.to_string());
        }
        let (live, group) = self.room(id, chat_id).await?;
        let set = live.whatsapp.set_title(&group, title).await;
        set.map_err(|error| error.to_string())
    }

    pub async fn write_rule(&self, id: &str, chat_id: &str) -> Result<WriteRule, String> {
        let live = self.live(id).await?;
        let rule = live.whatsapp.write_rule(local(id, chat_id)?).await;
        rule.map_err(|error| error.to_string())
    }

    pub async fn set_role(
        &self,
        id: &str,
        chat_id: &str,
        user: &str,
        role: Role,
    ) -> Result<(), String> {
        let (live, group) = self.room(id, chat_id).await?;
        let user = crm_chat_network::user_id(user);
        let set = live.whatsapp.set_role(&group, user, role).await;
        set.map_err(|error| error.to_string())
    }

    pub async fn group_rules(&self, id: &str, chat_id: &str) -> Result<GroupRules, String> {
        let (live, group) = self.room(id, chat_id).await?;
        let known = live.whatsapp.group(&group).await;
        let known = known.map_err(|error| error.to_string())?;
        let mut refused = Vec::new();
        if known.quiet {
            refused.extend(MemberRight::SENDING);
        }
        if known.admins_add {
            refused.push(MemberRight::Invite);
        }
        if known.locked {
            refused.push(MemberRight::ChangeInfo);
        }
        Ok(GroupRules {
            refused,
            slow: 0,
            choices: CHOICES.to_vec(),
        })
    }

    pub async fn set_refused(
        &self,
        id: &str,
        chat_id: &str,
        refused: &[MemberRight],
    ) -> Result<(), String> {
        let (live, group) = self.room(id, chat_id).await?;
        let set = live.whatsapp.set_refused(&group, refused).await;
        set.map_err(|error| error.to_string())
    }

    pub async fn invite_links(&self, id: &str, chat_id: &str) -> Result<Vec<InviteLink>, String> {
        let (live, group) = self.room(id, chat_id).await?;
        let link = live.whatsapp.the_link(&group).await;
        Ok(vec![link.map_err(|error| error.to_string())?])
    }

    pub async fn rule_link(
        &self,
        id: &str,
        chat_id: &str,
        rules: &LinkRules,
    ) -> Result<InviteLink, String> {
        let (live, group) = self.room(id, chat_id).await?;
        let link = live.whatsapp.rule_link(&group, rules).await;
        link.map_err(|error| error.to_string())
    }

    pub async fn end_link(&self, id: &str, chat_id: &str) -> Result<(), String> {
        let (live, group) = self.room(id, chat_id).await?;
        let made = live.whatsapp.link(&group, true).await;
        made.map(|_| ()).map_err(|error| error.to_string())
    }

    pub async fn join_asks(&self, id: &str, chat_id: &str) -> Result<Vec<JoinAsk>, String> {
        let (live, group) = self.room(id, chat_id).await?;
        let asked = live.whatsapp.asking(&group).await;
        let asked = asked.map_err(|error| error.to_string())?;
        let mut asks = Vec::new();
        for one in asked {
            let someone = live.whatsapp.someone(&one.jid);
            let who = person(id, &someone.map_err(|error| error.to_string())?);
            asks.push(JoinAsk {
                user: core::Sender {
                    id: who.user,
                    name: who.name,
                },
                about: String::new(),
                date: one
                    .request_time
                    .and_then(|time| i64::try_from(time).ok())
                    .unwrap_or_default(),
            });
        }
        Ok(asks)
    }

    pub async fn answer_ask(
        &self,
        id: &str,
        chat_id: &str,
        user: &str,
        accept: bool,
    ) -> Result<(), String> {
        let (live, group) = self.room(id, chat_id).await?;
        let user = crm_chat_network::user_id(user);
        let answered = live.whatsapp.answer_ask(&group, user, accept).await;
        answered.map_err(|error| error.to_string())
    }

    /// Whether this account is in a chat. But for channels, WhatsApp lists
    /// only chats it is, or was, in; there is none to join but by its link.
    pub async fn membership(&self, id: &str, chat_id: &str) -> Result<Membership, String> {
        let live = self.live(id).await?;
        let chat = local(id, chat_id)?;
        if channels::is(chat) {
            return self.in_channel(&live, chat).await;
        }
        let place = live.whatsapp.inner.store.read(|db| db.room(chat));
        let (_, place) = place.map_err(|error| store_error(error).to_string())?;
        Ok(Membership {
            member: place != Place::Out,
            ..Membership::default()
        })
    }

    /// An invite link's group, a channel or a post in it, or the chat with
    /// a number.
    pub async fn open_link(&self, id: &str, url: &str) -> Result<LinkTarget, String> {
        let live = self.live(id).await?;
        if let Some(found) = self.open_channel_link(id, &live, url).await? {
            return Ok(found);
        }
        if let Some(code) = invite_code(url) {
            let (invite, inside) = match live.whatsapp.invite(url, &code).await {
                Ok(found) => found,
                Err(Error::Unsupported(reason)) => return Ok(LinkTarget::Notice { reason }),
                Err(error) => return Err(error.to_string()),
            };
            let chat = inside
                .and_then(|group| live.whatsapp.chat(&ids::bare(&group).to_string()).ok())
                .map(|chat| preview(id, &chat));
            return Ok(LinkTarget::Invite { invite, chat });
        }
        let Some(number) = number_of(url) else {
            return Ok(LinkTarget::External);
        };
        let found = live.whatsapp.on_whatsapp(&[number]).await;
        let found = found.map_err(|error| error.to_string())?;
        let Some((_, jid)) = found.into_iter().next() else {
            return Ok(LinkTarget::Notice {
                reason: "This number is not on WhatsApp.".into(),
            });
        };
        Ok(LinkTarget::Chat {
            chat: self.person_chat(id, &jid.to_string()).await?,
            membership: Membership::default(),
        })
    }

    pub async fn join_by_invite(&self, id: &str, link: &str) -> Result<Joined, String> {
        let live = self.live(id).await?;
        let joined = live.whatsapp.join(link).await;
        let joined = joined.map_err(|error| error.to_string())?;
        Ok(joined.map_or(Joined::Requested, |chat| Joined::Joined {
            chat: Box::new(preview(id, &chat)),
        }))
    }

    pub async fn invite_link(&self, id: &str, chat_id: &str) -> Result<String, String> {
        let chat = local(id, chat_id)?;
        if channels::is(chat) {
            return self.channel_link(&self.live(id).await?, chat).await;
        }
        let (live, group) = self.room(id, chat_id).await?;
        let link = live.whatsapp.link(&group, false).await;
        link.map_err(|error| error.to_string())
    }

    pub async fn add_member(&self, id: &str, chat_id: &str, user: &str) -> Result<(), String> {
        let (live, group) = self.room(id, chat_id).await?;
        let user = crm_chat_network::user_id(user);
        let added = live.whatsapp.add_member(&group, user).await;
        added.map_err(|error| error.to_string())
    }

    pub async fn invite_member(&self, id: &str, chat_id: &str, user: &str) -> Result<(), String> {
        let (live, group) = self.room(id, chat_id).await?;
        let user = crm_chat_network::user_id(user);
        let sent = live.whatsapp.invite_member(&group, user).await;
        sent.map_err(|error| error.to_string())
    }
}

/// Whether a word of someone's name, or their number, starts with `query`.
fn matches(someone: &Someone, query: &str) -> bool {
    let query = query.trim().to_lowercase();
    let name = someone.name.to_lowercase();
    let number = someone.phone.trim_start_matches('+');
    name.starts_with(&query)
        || name.split_whitespace().any(|word| word.starts_with(&query))
        || number.starts_with(query.trim_start_matches('+'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;
    use whatsapp_rust::wacore_binary::builder::NodeBuilder;

    const GROUP: &str = "120363@g.us";

    #[test]
    fn links_into_groups_and_to_people() {
        let code = "AbCdEfGhIjKlMnOpQrStUv";
        for url in [
            format!("https://chat.whatsapp.com/{code}"),
            format!("http://chat.whatsapp.com/invite/{code}?mode=ac_t"),
            format!("chat.whatsapp.com/{code}/"),
            format!("whatsapp://chat?code={code}"),
            format!("whatsapp://chat/?code={code}"),
        ] {
            assert_eq!(invite_code(&url).as_deref(), Some(code), "{url}");
            assert_eq!(number_of(&url), None, "{url}");
        }
        for url in [
            "https://wa.me/15550001111",
            "wa.me/15550001111?text=hi",
            "https://api.whatsapp.com/send?phone=15550001111&text=hi",
            "https://api.whatsapp.com/send/?phone=%2B15550001111",
            "whatsapp://send?phone=+15550001111",
        ] {
            assert_eq!(number_of(url).as_deref(), Some("15550001111"), "{url}");
            assert_eq!(invite_code(url), None, "{url}");
        }
        for url in [
            "https://chat.whatsapp.com/",
            "https://example.com/chat.whatsapp.com/AbCdEfGhIjKl",
            "https://wa.me/message/ABCDEFGH",
            "https://wa.me/",
            "ftp://wa.me/15550001111",
        ] {
            assert_eq!((invite_code(url), number_of(url)), (None, None), "{url}");
        }
    }

    #[test]
    fn a_group_only_admins_write_in_is_closed_to_members() {
        let store = Store::memory();
        store
            .write(|db| {
                db.ensure_chat(GROUP, ChatKind::Group)?;
                assert_eq!(db.room(GROUP)?, (false, Place::Unknown));
                // Not known yet what this account is there: it may try.
                let told = learn(db, GROUP, &GroupNotificationAction::Announce)?;
                assert!(told.is_empty());
                assert_eq!(db.room(GROUP)?, (true, Place::Unknown));
                let told = keep(db, GROUP, true, Place::Member)?;
                assert_eq!(told.len(), 2, "the row, and the rules");
                let row = db.chat(GROUP)?.unwrap();
                assert_eq!(view::chat(db, &row)?.closed, Some(Closed::AdminsOnly));
                assert!(keep(db, GROUP, true, Place::Member)?.is_empty());
                keep(db, GROUP, true, Place::Admin)?;
                assert_eq!(view::chat(db, &row)?.closed, None);
                keep(db, GROUP, false, Place::Out)?;
                assert_eq!(view::chat(db, &row)?.closed, Some(Closed::NotMember));
                let told = learn(db, GROUP, &GroupNotificationAction::NotAnnounce)?;
                assert!(told.is_empty(), "still out of it");
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn one_who_is_added_again_may_write_again() {
        let me = "15559990000@s.whatsapp.net";
        let brought = |quiet: bool, kind: Option<&'static str>| {
            let mut own = NodeBuilder::new("participant")
                .attr("jid", "99@lid")
                .attr("phone_number", me);
            if let Some(kind) = kind {
                own = own.attr("type", kind);
            }
            let mut inside = vec![own.build()];
            if quiet {
                inside.push(NodeBuilder::new("announcement").build());
            }
            let group = NodeBuilder::new("group").children(inside).build();
            let raw = NodeBuilder::new("create").children([group]).build();
            GroupNotificationAction::create().raw(raw).build()
        };
        let store = Store::memory();
        store
            .write(|db| {
                db.set_meta("account", me)?;
                db.ensure_chat(GROUP, ChatKind::Group)?;
                keep(db, GROUP, false, Place::Out)?;
                let told = learn(db, GROUP, &brought(false, None))?;
                assert_eq!(told.len(), 2, "the row, and the rules");
                assert_eq!(db.room(GROUP)?, (false, Place::Member));
                learn(db, GROUP, &brought(true, Some("admin")))?;
                assert_eq!(db.room(GROUP)?, (true, Place::Admin));
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn a_member_is_found_by_name_or_number() {
        let someone = Someone {
            name: "Ann Lee".into(),
            phone: "+15550001111".into(),
            ..Someone::default()
        };
        for query in ["", "an", "Lee", "+1555", "1555"] {
            assert!(matches(&someone, query), "{query}");
        }
        assert!(!matches(&someone, "nn"));
    }
}
