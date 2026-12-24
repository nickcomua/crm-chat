//! Looking after groups, channels and folders (`scenarios/rooms.feature`).
//! A owns every group and channel here, so A's account acts through
//! `members`, `editChat`, `moderation`, `inviteLinks`, `clearHistory`,
//! `editFolders`, `related`, `forums`, `joining` and `pinChats`, and B's
//! side is read from B's account. The run takes what it made down at its
//! end (`crate::groups`).

use std::collections::BTreeMap;
use std::time::Duration;

use anyhow::{anyhow, bail, ensure, Context as _, Result};
use crm_chat_core::{
    AdminRight, Audience, CardKind, Folder, FolderRules, ForumTopic, Joined, LinkRules, Member,
    MemberFilter, Message, PrivacyKey, PrivacyRule, Role,
};
use crm_chat_network::{user_id, Joining, Moderation, PinChats};

use super::Args;
use crate::eventually;
use crate::groups::Own;
use crate::sentence::ChatRef;
use crate::world::World;

/// How long a change may take to be seen.
pub(super) const HEARD: Duration = Duration::from_secs(30);

/// What a scenario of these made, until its later steps need it.
#[derive(Debug, Default)]
pub struct Kept {
    pub(super) link: Option<String>,
    /// The folders, by name.
    folders: BTreeMap<String, i32>,
    /// A's folders before the first of them, where the network told them.
    pub(super) folders_before: Option<Vec<Folder>>,
    /// The public channel A looks at, and the icon it gave a topic
    /// (`steps/live_rooms.rs`).
    pub(super) looked_at: Option<String>,
    pub(super) icon: Option<String>,
}

/// The capability a scenario's tag promised.
pub(super) fn has<'a, T: ?Sized>(capability: Option<&'a T>, name: &str) -> Result<&'a T> {
    capability.ok_or_else(|| anyhow!("the network has no {name}"))
}

fn runs(w: &World) -> Result<&dyn Moderation> {
    has(w.a.moderation(), "moderation")
}

pub(super) fn joins(w: &World) -> Result<&dyn Joining> {
    has(w.a.joining(), "join")
}

pub(super) fn group(a: &Args, at: usize) -> ChatRef {
    ChatRef::Group(a.text(at).to_owned())
}

/// B's id, as A's account may be told it.
pub(super) async fn b_user(w: &World) -> Result<String> {
    has(w.b_other.network.group_admin(), "groupAdmin")?
        .own_user_id(&w.b_other.id)
        .await
        .context("B's user id")
}

/// Whether a member is B. Instagram's messages know people by another id
/// than its members' list does: then the name says it.
pub(super) fn is_b(w: &World, member: &Member, user: &str) -> bool {
    user_id(&member.user.id) == user_id(user)
        || (!w.b_name().is_empty() && !member.own && member.user.name == w.b_name())
}

/// `A has the group … of its own with B in it`, the forum, the channel.
pub async fn own(w: &mut World, a: Args, own: Own) -> Result<()> {
    if !w.online {
        w.come_online(false).await?;
    }
    let run = w.run.clone();
    run.groups.ensure_own(&run, a.text(0), own).await?;
    if own != Own::Group {
        return Ok(());
    }
    // An earlier scenario may have removed B, who may still have its chat.
    let chat = group(&a, 0);
    if !b_is_in(w, &chat).await {
        let user = b_user(w).await?;
        let id = w.a_chat(&chat).await?;
        match w.a.joining() {
            Some(joining) => joining.add_member(&w.aid, &id, &user).await?,
            None => {
                has(w.a.group_admin(), "groupAdmin")?
                    .add_to_group(&w.aid, &id, &user)
                    .await?;
            }
        }
        eventually!(HEARD, {
            ensure!(b_is_in(w, &chat).await, "B is not in the group");
            Ok(())
        })
        .with_context(|| format!("B has no chat for {chat:?}, or is out of it"))?;
    }
    Ok(())
}

/// Whether B's account has the group, and is in it as far as it says.
async fn b_is_in(w: &World, chat: &ChatRef) -> bool {
    let Ok(id) = w.b_chat(chat).await else {
        return false;
    };
    let b = &w.b_other;
    match b.network.joining() {
        // One that does not say is taken at its list.
        Some(joining) => joining
            .membership(&b.id, &id)
            .await
            .map_or(true, |there| there.member),
        None => true,
    }
}

/// Everyone in the group, as A's account lists them.
async fn members(w: &World, chat: &ChatRef) -> Result<Vec<Member>> {
    let id = w.a_chat(chat).await?;
    let page = has(w.a.members_of(), "members")?
        .members(&w.aid, &id, MemberFilter::All, "", None)
        .await?;
    Ok(page.members)
}

pub async fn counts(w: &mut World, a: Args) -> Result<()> {
    let chat = group(&a, 0);
    // Where a group is three people or more, C is in it too.
    let wanted = usize::try_from(a.n(1)?)? + usize::from(w.run.groups.has_c(a.text(0)));
    eventually!(HEARD, {
        let known = members(w, &chat).await?;
        ensure!(known.len() == wanted, "it has {}", known.len());
        ensure!(
            known.iter().any(|member| member.own),
            "A is not among its members"
        );
        Ok(())
    })
}

/// What B is to be in a group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum As {
    Member,
    Admin,
    /// An admin with words beside the name.
    Called,
}

pub async fn b_is(w: &mut World, a: Args, wanted: As) -> Result<()> {
    let admin = wanted != As::Member;
    let chat = group(&a, 0);
    let user = b_user(w).await?;
    eventually!(HEARD, {
        let known = members(w, &chat).await?;
        let b = known
            .iter()
            .find(|member| is_b(w, member, &user))
            .ok_or_else(|| anyhow!("B is not in it"))?;
        ensure!(
            matches!(b.role, Role::Admin { .. }) == admin && (admin || b.role == Role::Member),
            "B is {:?}",
            b.role
        );
        ensure!(
            wanted != As::Called || b.tag == a.text(1),
            "B is called {:?}",
            b.tag
        );
        Ok(())
    })
}

pub async fn b_is_out(w: &mut World, a: Args) -> Result<()> {
    let chat = group(&a, 0);
    let user = b_user(w).await?;
    eventually!(HEARD, {
        let known = members(w, &chat).await?;
        let inside = known.iter().any(|member| is_b(w, member, &user));
        ensure!(!inside, "B is still among its members");
        Ok(())
    })
}

pub(super) async fn set_role(w: &World, chat: &ChatRef, role: Role) -> Result<()> {
    let user = b_user(w).await?;
    let id = w.a_chat(chat).await?;
    Ok(runs(w)?.set_role(&w.aid, &id, &user, role).await?)
}

pub async fn makes_admin(w: &mut World, a: Args, called: bool) -> Result<()> {
    let chat = group(&a, 0);
    let rights = vec![AdminRight::Pin, AdminRight::Invite];
    set_role(w, &chat, Role::Admin { rights }).await?;
    if !called {
        return Ok(());
    }
    let user = b_user(w).await?;
    let id = w.a_chat(&chat).await?;
    runs(w)?.set_tag(&w.aid, &id, &user, a.text(1)).await?;
    Ok(())
}

pub async fn makes_plain(w: &mut World, a: Args) -> Result<()> {
    set_role(w, &group(&a, 0), Role::Member).await
}

pub async fn removes(w: &mut World, a: Args) -> Result<()> {
    set_role(w, &group(&a, 0), Role::Left).await
}

/// A group of A's that B was never in, taken down at the run's end.
pub async fn without_b(w: &mut World, a: Args) -> Result<()> {
    let alias = a.text(0);
    let title = crate::groups::title_for(alias, &w.run.nonce);
    let joining = has(w.a.joining(), "join")?;
    let made = joining.create_chat(&w.aid, &title, "", false).await?;
    let made = crate::groups::Made {
        title,
        a_chat: made.id,
        of_b: false,
    };
    w.run.groups.note(alias, made);
    Ok(())
}

/// B's setting, whichever group: it is noted first, to be put back.
pub async fn b_is_shy(w: &mut World, _: Args) -> Result<()> {
    let b = &w.b_other;
    let privacy = has(b.network.privacy_rules(), "privacy")?;
    let before = privacy.privacy(&b.id).await?;
    let before = before.into_iter().find(|one| one.key == PrivacyKey::Groups);
    let before = before.context("nobody is asked who may add them to groups")?;
    w.run.up.lock().await.b_privacy.get_or_insert(before);
    let nobody = PrivacyRule {
        audience: Audience::Nobody,
        always: Vec::new(),
        never: Vec::new(),
    };
    privacy
        .set_privacy(&b.id, PrivacyKey::Groups, nobody)
        .await?;
    let now = privacy.privacy(&b.id).await?;
    let now = now.iter().find(|one| one.key == PrivacyKey::Groups);
    ensure!(
        now.is_some_and(|one| one.audience == Audience::Nobody),
        "asked again, the network says {:?} may add B",
        now.map(|one| one.audience)
    );
    // Set a second before, WhatsApp still let A add B (2026-12-23).
    if w.run.network == "whatsapp" {
        tokio::time::sleep(Duration::from_secs(60)).await;
    }
    Ok(())
}

pub async fn cannot_add(w: &mut World, a: Args) -> Result<()> {
    let user = b_user(w).await?;
    let id = w.a_chat(&group(&a, 0)).await?;
    let added = joins(w)?.add_member(&w.aid, &id, &user).await;
    ensure!(added.is_err(), "B was added");
    b_is_out(w, a).await
}

pub async fn invites_b(w: &mut World, a: Args) -> Result<()> {
    let user = b_user(w).await?;
    let id = w.a_chat(&group(&a, 0)).await?;
    joins(w)?.invite_member(&w.aid, &id, &user).await?;
    Ok(())
}

/// B presses the button of the newest invite A sent; the setting is put
/// back then.
pub async fn b_takes_invite(w: &mut World, a: Args) -> Result<()> {
    let title = w.alias(a.text(0));
    let (message, button) = eventually!(HEARD, {
        let known = w.b_messages(&ChatRef::Direct).await?;
        let invite = known.iter().rev().find_map(|message| {
            let extras = message.extras.as_ref()?;
            let card = extras.card.as_ref()?;
            let ours = card.kind == CardKind::Invite && card.title == title && !message.outgoing;
            let button = extras.buttons.iter().flatten().next()?;
            ours.then(|| (message.id.clone(), button.id.clone()))
        });
        invite.ok_or_else(|| anyhow!("B has no invite to take"))
    })?;
    let chat = w.b_chat(&ChatRef::Direct).await?;
    let b = &w.b_other;
    has(b.network.bots(), "bots")?
        .press_button(&b.id, &chat, &message, &button)
        .await?;
    let before = w.run.up.lock().await.b_privacy.clone();
    if let Some(before) = before {
        super::settings::put_privacy_back(b.network.as_ref(), &b.id, &before).await?;
        w.run.up.lock().await.b_privacy = None;
    }
    Ok(())
}

pub async fn log_names_b(w: &mut World, a: Args) -> Result<()> {
    let chat = group(&a, 0);
    eventually!(HEARD, {
        let id = w.a_chat(&chat).await?;
        let log = runs(w)?.admin_log(&w.aid, &id, None).await?;
        let said: Vec<_> = log.actions.iter().map(|done| done.text.as_str()).collect();
        ensure!(
            said.iter().any(|text| text.contains(w.b_name())),
            "none names B: {said:?}"
        );
        Ok(())
    })
}

/// A puts a word before the group's name, or takes it off again. The run
/// knows the group by its new name at once.
pub async fn renames(w: &mut World, a: Args, on: bool) -> Result<()> {
    let (word, alias) = (a.text(0), a.text(1));
    let old = w.alias(alias);
    let new = if on {
        format!("{word} {old}")
    } else {
        let bare = old.strip_prefix(&format!("{word} "));
        bare.ok_or_else(|| anyhow!("{old:?} has no {word:?} before it"))?
            .to_owned()
    };
    let id = w.a_chat(&group(&a, 1)).await?;
    has(w.a.edit_chat(), "editChat")?
        .set_title(&w.aid, &id, &new)
        .await?;
    w.run.groups.renamed(alias, &new);
    Ok(())
}

/// B's list has the group by the name it has now.
pub async fn b_sees_name(w: &mut World, a: Args, word: bool) -> Result<()> {
    let chat = group(&a, usize::from(word));
    let title = w.alias(a.text(usize::from(word)));
    ensure!(
        !word || title.starts_with(a.text(0)),
        "the group is called {title:?}"
    );
    eventually!(HEARD, { w.b_chat(&chat).await })?;
    Ok(())
}

pub async fn makes_link(w: &mut World, a: Args) -> Result<()> {
    let id = w.a_chat(&group(&a, 0)).await?;
    let rules = LinkRules {
        name: "Scenario".into(),
        asks: true,
        ..LinkRules::default()
    };
    let made = has(w.a.invites(), "inviteLinks")?
        .make_link(&w.aid, &id, &rules)
        .await?;
    ensure!(made.asks && !made.ended, "it is {made:?}");
    w.room.link = Some(made.link);
    Ok(())
}

fn link(w: &World) -> Result<String> {
    let link = w.room.link.clone();
    link.ok_or_else(|| anyhow!("A made no invite link in this scenario"))
}

/// A opens the group's own link, as one it was sent.
pub async fn opens_link(w: &mut World, a: Args) -> Result<()> {
    let id = w.a_chat(&group(&a, 0)).await?;
    let link = joins(w)?.invite_link(&w.aid, &id).await?;
    let opened = joins(w)?.open_link(&w.aid, &link).await;
    w.link = Some(opened.map_err(|error| error.to_string()));
    Ok(())
}

pub async fn b_asks(w: &mut World, _: Args) -> Result<()> {
    let link = link(w)?;
    let joined = has(w.b_other.network.joining(), "join")?
        .join_by_invite(&w.b_other.id, &link)
        .await?;
    ensure!(
        matches!(joined, Joined::Requested),
        "B is in without asking"
    );
    Ok(())
}

pub async fn b_among_asking(w: &mut World, a: Args) -> Result<()> {
    let chat = group(&a, 0);
    let user = b_user(w).await?;
    eventually!(HEARD, {
        let id = w.a_chat(&chat).await?;
        let asks = has(w.a.invites(), "inviteLinks")?
            .join_asks(&w.aid, &id)
            .await?;
        let asked = asks
            .iter()
            .any(|ask| user_id(&ask.user.id) == user_id(&user));
        ensure!(asked, "{} ask, B does not", asks.len());
        Ok(())
    })
}

pub async fn lets_in(w: &mut World, a: Args) -> Result<()> {
    let user = b_user(w).await?;
    let id = w.a_chat(&group(&a, 0)).await?;
    has(w.a.invites(), "inviteLinks")?
        .answer_ask(&w.aid, &id, &user, true)
        .await?;
    Ok(())
}

pub async fn ends_link(w: &mut World, a: Args) -> Result<()> {
    let link = link(w)?;
    let id = w.a_chat(&group(&a, 0)).await?;
    has(w.a.invites(), "inviteLinks")?
        .end_link(&w.aid, &id, &link)
        .await?;
    Ok(())
}

pub async fn link_ended(w: &mut World, a: Args) -> Result<()> {
    let link = link(w)?;
    let id = w.a_chat(&group(&a, 0)).await?;
    eventually!(HEARD, {
        let links = has(w.a.invites(), "inviteLinks")?
            .invite_links(&w.aid, &id)
            .await?;
        let lives = links.iter().any(|known| known.link == link && !known.ended);
        ensure!(!lives, "the link still lets people in");
        Ok(())
    })
}

pub async fn clears(w: &mut World, a: Args, everyone: bool) -> Result<()> {
    let id = w.a_chat(&group(&a, 0)).await?;
    let clears = has(w.a.clears_history(), "clearHistory")?;
    let rule = clears.clear_rule(&w.aid, &id).await?;
    let may = if everyone { rule.everyone } else { rule.own };
    ensure!(may, "A may not clear it (everyone: {everyone}): {rule:?}");
    clears.clear_history(&w.aid, &id, 0, 0, everyone).await?;
    Ok(())
}

pub async fn gone_for_both(w: &mut World, a: Args) -> Result<()> {
    let chat = group(&a, 1);
    eventually!(HEARD, {
        let id = w.a_chat(&chat).await?;
        let still = |messages: &[Message]| {
            messages
                .iter()
                .any(|message| !message.deleted && w.is(&message.text, a.text(0)))
        };
        ensure!(!still(&w.history(&id).await?), "A still has it");
        ensure!(!still(&w.b_messages(&chat).await?), "B still has it");
        Ok(())
    })
}

// Topics.

pub(super) async fn topic(w: &World, name: &str, forum: &str) -> Result<(String, ForumTopic)> {
    let id = w.a_chat(&ChatRef::Group(forum.to_owned())).await?;
    let page = has(w.a.forums(), "forums")?
        .forum_topics(&w.aid, &id, None)
        .await?;
    let names: Vec<_> = page.topics.iter().map(|t| t.info.name.clone()).collect();
    let found = page.topics.into_iter().find(|t| t.info.name == name);
    let found = found.ok_or_else(|| anyhow!("no topic {name:?} among {names:?}"))?;
    Ok((id, found))
}

pub async fn makes_topic(w: &mut World, a: Args) -> Result<()> {
    let (name, forum) = (a.text(0), a.text(1));
    let id = w.a_chat(&ChatRef::Group(forum.to_owned())).await?;
    has(w.a.forums(), "forums")?
        .create_topic(&w.aid, &id, name)
        .await?;
    eventually!(HEARD, { topic(w, name, forum).await })?;
    Ok(())
}

pub async fn renames_topic(w: &mut World, a: Args) -> Result<()> {
    let (id, known) = topic(w, a.text(0), a.text(1)).await?;
    has(w.a.forums(), "forums")?
        .edit_topic(&w.aid, &id, known.info.id, a.text(2), None)
        .await?;
    Ok(())
}

pub async fn has_topic(w: &mut World, a: Args) -> Result<()> {
    eventually!(HEARD, { topic(w, a.text(1), a.text(0)).await })?;
    Ok(())
}

/// Pins the topic, or closes it.
pub async fn keeps_topic(w: &mut World, a: Args, pins: bool) -> Result<()> {
    let (id, known) = topic(w, a.text(0), a.text(1)).await?;
    let forums = has(w.a.forums(), "forums")?;
    let topic = known.info.id;
    if pins {
        forums.set_topic_pinned(&w.aid, &id, topic, true).await?;
    } else {
        forums.set_topic_closed(&w.aid, &id, topic, true).await?;
    }
    Ok(())
}

pub async fn topic_is(w: &mut World, a: Args, pinned: bool) -> Result<()> {
    eventually!(HEARD, {
        let (_, known) = topic(w, a.text(0), a.text(1)).await?;
        let is = if pinned {
            known.pinned
        } else {
            known.info.closed
        };
        ensure!(is, "it is {known:?}");
        Ok(())
    })
}

// Folders.

pub async fn makes_folder(w: &mut World, a: Args) -> Result<()> {
    let chat = w.a_chat(&a.chat(1)?).await?;
    if w.room.folders_before.is_none() {
        // An account with no folder may be told of none.
        w.room.folders_before = Some(super::live_rooms::folders(w).unwrap_or_default());
    }
    let rules = FolderRules {
        title: a.text(0).into(),
        chats: vec![chat],
        ..FolderRules::default()
    };
    let folder = has(w.a.edit_folders(), "editFolders")?
        .save_folder(&w.aid, None, &rules)
        .await?;
    w.run.up.lock().await.a_folders.push(folder);
    w.room.folders.insert(a.text(0).to_owned(), folder);
    Ok(())
}

pub(super) fn folder(w: &World, name: &str) -> Result<i32> {
    let folder = w.room.folders.get(name).copied();
    folder.ok_or_else(|| anyhow!("A made no folder {name:?} in this scenario"))
}

pub async fn in_folder(w: &mut World, a: Args) -> Result<()> {
    let folder = folder(w, a.text(1))?;
    let chat = a.chat(0)?;
    eventually!(HEARD, {
        let row = w.row(&chat).await?;
        ensure!(
            row.folders.contains(&folder),
            "it is in the folders {:?}, not in {folder}",
            row.folders
        );
        let rules = has(w.a.edit_folders(), "editFolders")?
            .folder_rules(&w.aid, folder)
            .await?;
        ensure!(rules.title == a.text(1), "it is called {:?}", rules.title);
        Ok(())
    })
}

pub async fn deletes_folder(w: &mut World, a: Args) -> Result<()> {
    let folder = folder(w, a.text(0))?;
    has(w.a.edit_folders(), "editFolders")?
        .delete_folder(&w.aid, folder)
        .await?;
    let mut up = w.run.up.lock().await;
    up.a_folders.retain(|known| *known != folder);
    Ok(())
}

pub async fn no_folder(w: &mut World, a: Args) -> Result<()> {
    let folder = folder(w, a.text(0))?;
    eventually!(HEARD, {
        let row = w.row(&ChatRef::Direct).await?;
        ensure!(!row.folders.contains(&folder), "the chat is still in it");
        let rules = has(w.a.edit_folders(), "editFolders")?
            .folder_rules(&w.aid, folder)
            .await;
        ensure!(rules.is_err(), "the folder is still there");
        Ok(())
    })
}

// A person.

pub async fn shares(w: &mut World, a: Args) -> Result<()> {
    let id = w.a_chat(&group(&a, 0)).await?;
    let direct = w.a_chat(&ChatRef::Direct).await?;
    eventually!(HEARD, {
        let shared = has(w.a.related(), "related")?
            .common_groups(&w.aid, &direct, None)
            .await?;
        ensure!(
            shared.chats.iter().any(|chat| chat.id == id),
            "it is not among the {} groups",
            shared.total
        );
        Ok(())
    })
}

// A channel of one's own, and the list.

pub async fn says_views(w: &mut World, a: Args) -> Result<()> {
    let id = w.a_chat(&ChatRef::Channel(a.text(1).to_owned())).await?;
    eventually!(HEARD, {
        let history = w.history(&id).await?;
        let post = history
            .iter()
            .find(|message| w.is(&message.text, a.text(0)));
        let post = post.ok_or_else(|| anyhow!("no such post"))?;
        ensure!(post.views.is_some_and(|views| views > 0), "no count yet");
        Ok(())
    })
}

/// A's pinned chats in the main list, first first.
async fn pinned(w: &World) -> Result<Vec<String>> {
    let mut rows = w.previews().await?;
    rows.retain(|row| row.pinned && !row.archived);
    rows.sort_by_key(|row| std::cmp::Reverse(row.order.parse::<i128>().unwrap_or(0)));
    Ok(rows.into_iter().map(|row| row.id).collect())
}

fn at(list: &[String], id: &str) -> Result<usize> {
    let place = list.iter().position(|known| known == id);
    place.ok_or_else(|| anyhow!("{id} is not pinned"))
}

pub async fn moves_above(w: &mut World, a: Args) -> Result<()> {
    let moved = w.a_chat(&a.chat(0)?).await?;
    let below = w.a_chat(&a.chat(1)?).await?;
    let mut order = eventually!(HEARD, {
        let order = pinned(w).await?;
        at(&order, &moved)?;
        at(&order, &below)?;
        Ok(order)
    })?;
    if at(&order, &moved)? < at(&order, &below)? {
        bail!("it is above already, so nothing would be checked");
    }
    order.retain(|known| known != &moved);
    let place = at(&order, &below)?;
    order.insert(place, moved);
    let pins: &dyn PinChats = has(w.a.pin_chats(), "pinChats")?;
    pins.order_pinned(&w.aid, &order, false).await?;
    Ok(())
}

pub async fn is_above(w: &mut World, a: Args) -> Result<()> {
    let upper = w.a_chat(&a.chat(0)?).await?;
    let lower = w.a_chat(&a.chat(1)?).await?;
    eventually!(HEARD, {
        let order = pinned(w).await?;
        ensure!(at(&order, &upper)? < at(&order, &lower)?, "it is below it");
        Ok(())
    })
}
