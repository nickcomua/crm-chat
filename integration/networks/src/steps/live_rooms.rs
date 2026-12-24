//! What only a real network can show of looking after groups, channels and
//! folders (`scenarios/live-only/rooms.feature`). As in [`super::rooms`],
//! all of it happens in what the run made. A folder is noted in
//! [`crate::hands::Up`] as it is made, so that one a failed scenario left is
//! deleted at the run's end ([`put_back`]).

use std::time::Duration;

use anyhow::{anyhow, bail, ensure, Context as _, Result};
use crm_chat_core::{
    Badge, ChatKind, Folder, LinkTarget, LiveEvent, MemberFilter, MemberRight, Message, Role,
    SendOptions, WriteRule,
};

use super::rooms::{b_user, folder, group, has, is_b, joins, set_role, topic, HEARD};
use super::Args;
use crate::eventually;
use crate::hands::{Hands, Up};
use crate::sentence::ChatRef;
use crate::world::{Run, World};

/// How long who is online in a group may take to be counted.
const COUNTED: Duration = Duration::from_secs(60);

fn hands(w: &World) -> Result<&dyn Hands> {
    w.run
        .hands
        .as_deref()
        .ok_or_else(|| anyhow!("the network has no test hooks"))
}

fn channel(a: &Args, at: usize) -> ChatRef {
    ChatRef::Channel(a.text(at).to_owned())
}

// A post's author.

pub async fn signs_posts(w: &mut World, a: Args) -> Result<()> {
    let id = w.a_chat(&channel(&a, 0)).await?;
    hands(w)?.sign_posts(&w.aid, &id).await
}

pub async fn a_wrote(w: &mut World, a: Args) -> Result<()> {
    let own = has(w.a.own_profile(), "ownDetails")?
        .own_details(&w.aid)
        .await?;
    let name = format!("{} {}", own.name, own.last_name).trim().to_owned();
    let id = w.a_chat(&channel(&a, 1)).await?;
    eventually!(HEARD, {
        let history = w.history(&id).await?;
        let post = history.iter().find(|post| w.is(&post.text, a.text(0)));
        let post = post.ok_or_else(|| anyhow!("no such post"))?;
        ensure!(
            post.author.as_deref() == Some(name.as_str()),
            "the author is {:?}, not A's name",
            post.author
        );
        Ok(())
    })
}

// Folders.

/// A's folders as the network last told them, in their order.
pub fn folders(w: &World) -> Result<Vec<Folder>> {
    let log = w.a_log.lock().unwrap_or_else(|e| e.into_inner());
    let told = log.iter().rev().find_map(|(_, event)| match event {
        LiveEvent::Folders { folders } => Some(folders.clone()),
        _ => None,
    });
    told.ok_or_else(|| anyhow!("the network told no folders"))
}

fn place(folders: &[Folder], id: i32) -> Result<usize> {
    let place = folders.iter().position(|folder| folder.id == id);
    place.ok_or_else(|| anyhow!("folder {id} is not among A's folders"))
}

pub async fn is_before(w: &mut World, a: Args) -> Result<()> {
    let (first, second) = (folder(w, a.text(0))?, folder(w, a.text(1))?);
    eventually!(HEARD, {
        let known = folders(w)?;
        ensure!(
            place(&known, first)? < place(&known, second)?,
            "it is after it"
        );
        Ok(())
    })
}

/// Only the one folder moves: A's own keep their order.
pub async fn puts_before(w: &mut World, a: Args) -> Result<()> {
    let (moved, below) = (folder(w, a.text(0))?, folder(w, a.text(1))?);
    let known = folders(w)?;
    let at = place(&known, below)?;
    ensure!(
        place(&known, moved)? > at,
        "it is before it already, so nothing would be checked"
    );
    let mut order: Vec<i32> = known.iter().map(|folder| folder.id).collect();
    order.retain(|id| *id != moved);
    order.insert(at, moved);
    has(w.a.edit_folders(), "editFolders")?
        .order_folders(&w.aid, &order)
        .await?;
    Ok(())
}

pub async fn as_they_were(w: &mut World, _: Args) -> Result<()> {
    let before = w.room.folders_before.clone();
    let before = before.context("A made no folder in this scenario")?;
    eventually!(HEARD, {
        let now = folders(w)?;
        ensure!(
            now == before,
            "A had {} folders and has {}, or in another order",
            before.len(),
            now.len()
        );
        Ok(())
    })
}

pub async fn links_folder(w: &mut World, a: Args) -> Result<()> {
    let id = folder(w, a.text(0))?;
    let folders = has(w.a.edit_folders(), "editFolders")?;
    let link = folders.folder_link(&w.aid, id).await?;
    let mut up = w.run.up.lock().await;
    up.a_folder_links.push((id, link.clone()));
    drop(up);
    ensure!(
        folders.folder_link(&w.aid, id).await? == link,
        "asked again, the folder has another link"
    );
    w.room.link = Some(link);
    Ok(())
}

fn folder_link(w: &World) -> Result<String> {
    let link = w.room.link.clone();
    link.ok_or_else(|| anyhow!("A made no link to a folder in this scenario"))
}

/// B looks where the link leads, and takes nothing of it.
pub async fn b_sees_folder(w: &mut World, a: Args) -> Result<()> {
    let link = folder_link(w)?;
    let wanted = usize::try_from(a.n(1)?)?;
    let (title, chats) = hands(w)?.read_folder_link(&w.b_other.id, &link).await?;
    ensure!(
        title == a.text(0) && chats == wanted,
        "it leads to {title:?} with {chats} chats"
    );
    Ok(())
}

pub async fn b_not_in_channel(w: &mut World, a: Args) -> Result<()> {
    let title = w.alias(a.text(0));
    let b = &w.b_other;
    let rows = b.network.chat_previews(&b.id).await?;
    ensure!(
        !rows.iter().any(|row| row.title == title),
        "B lists the channel"
    );
    Ok(())
}

pub async fn ends_folder_link(w: &mut World, a: Args) -> Result<()> {
    let (id, link) = (folder(w, a.text(0))?, folder_link(w)?);
    hands(w)?.end_folder_link(&w.aid, id, &link).await?;
    let mut up = w.run.up.lock().await;
    up.a_folder_links.retain(|(_, known)| *known != link);
    Ok(())
}

pub async fn link_leads_nowhere(w: &mut World, _: Args) -> Result<()> {
    let link = folder_link(w)?;
    eventually!(HEARD, {
        let found = hands(w)?.read_folder_link(&w.b_other.id, &link).await;
        ensure!(found.is_err(), "it still leads to a folder");
        Ok(())
    })
}

/// Ends the links and deletes the folders a failed scenario left on A.
pub async fn put_back(run: &Run, up: &mut Up, stayed: &mut Vec<(String, String)>) {
    let links = std::mem::take(&mut up.a_folder_links);
    let folders = std::mem::take(&mut up.a_folders);
    if links.is_empty() && folders.is_empty() {
        return;
    }
    let _ = run.a.restore().await;
    crate::world::ready(run.a.as_ref(), &run.a_id, run.connect).await;
    if let Some(hands) = &run.hands {
        for (folder, link) in links {
            println!("  ending the link of folder {folder}");
            if let Err(error) = hands.end_folder_link(&run.a_id, folder, &link).await {
                stayed.push((format!("the link of folder {folder}"), format!("{error:#}")));
            }
        }
    }
    let Some(edit) = run.a.edit_folders() else {
        return;
    };
    for folder in folders {
        println!("  deleting folder {folder}");
        if let Err(error) = edit.delete_folder(&run.a_id, folder).await {
            stayed.push((format!("A's folder {folder}"), error.to_string()));
        }
    }
}

// A public channel, which A only looks at.

pub async fn looks_at_channel(w: &mut World, a: Args) -> Result<()> {
    let opened = joins(w)?.open_link(&w.aid, a.text(0)).await?;
    let chat = match opened {
        LinkTarget::Chat { chat, .. } => chat,
        LinkTarget::Notice { reason } => bail!("the link leads to no chat: {reason}"),
        _ => bail!("the link leads to something else than a chat"),
    };
    ensure!(chat.kind == ChatKind::Channel, "it is a {:?}", chat.kind);
    w.room.looked_at = Some(chat.id);
    Ok(())
}

fn looked_at(w: &World) -> Result<String> {
    let chat = w.room.looked_at.clone();
    chat.ok_or_else(|| anyhow!("A looked at no channel in this scenario"))
}

pub async fn has_badge(w: &mut World, a: Args) -> Result<()> {
    let wanted = match a.text(0) {
        "Verified" => Badge::Verified,
        "Premium" => Badge::Premium,
        other => bail!("no badge {other:?}"),
    };
    let id = looked_at(w)?;
    eventually!(HEARD, {
        let profile = has(w.a.profiles(), "profile")?
            .chat_profile(&w.aid, &id)
            .await?;
        ensure!(
            profile.badge == Some(wanted),
            "it has the badge {:?}",
            profile.badge
        );
        Ok(())
    })
}

pub async fn similar_named(w: &mut World, _: Args) -> Result<()> {
    let id = looked_at(w)?;
    let found = has(w.a.related(), "related")?
        .similar_channels(&w.aid, &id)
        .await?;
    ensure!(!found.chats.is_empty(), "no channel is like it");
    println!(
        "    {} channels named, of {}",
        found.chats.len(),
        found.total
    );
    for chat in &found.chats {
        ensure!(
            chat.kind == ChatKind::Channel && !chat.title.is_empty() && chat.id != id,
            "one is {chat:?}"
        );
    }
    Ok(())
}

// Who is online, and what a group says of itself.

/// The profile's count is that of the members who are online, and the
/// network told it by itself too, as the open chat's header needs.
pub async fn says_online(w: &mut World, a: Args) -> Result<()> {
    let chat = group(&a, 0);
    let user = b_user(w).await?;
    let id = w.a_chat(&chat).await?;
    let profiles = has(w.a.profiles(), "profile")?;
    // As the page does while the profile is open.
    profiles.count_online(&w.aid, &id, true).await?;
    let counted = counted(w, &id, &user).await;
    profiles.count_online(&w.aid, &id, false).await?;
    let count = counted?;
    println!("    {count} are online");
    let log = w.a_log.lock().unwrap_or_else(|e| e.into_inner());
    let told = log.iter().any(|(_, event)| {
        matches!(event, LiveEvent::Headcount { chat_id, online, .. }
            if *chat_id == id && *online == count)
    });
    ensure!(told, "the network never told the count by itself");
    Ok(())
}

async fn counted(w: &World, id: &str, user: &str) -> Result<i32> {
    eventually!(COUNTED, {
        let profile = has(w.a.profiles(), "profile")?
            .chat_profile(&w.aid, id)
            .await?;
        let page = has(w.a.members_of(), "members")?
            .members(&w.aid, id, MemberFilter::All, "", None)
            .await?;
        let online: Vec<_> = page.members.iter().filter(|m| m.online).collect();
        ensure!(
            online.iter().any(|member| is_b(w, member, user)),
            "B is not online among the members"
        );
        ensure!(
            usize::try_from(profile.online)? == online.len(),
            "the profile says {}, and {} members are online",
            profile.online,
            online.len()
        );
        Ok(profile.online)
    })
}

pub async fn b_reads_description(w: &mut World, a: Args) -> Result<()> {
    let chat = group(&a, 1);
    let b = &w.b_other;
    eventually!(Duration::from_secs(90), {
        let id = w.b_chat(&chat).await?;
        let profile = has(b.network.profiles(), "profile")?
            .chat_profile(&b.id, &id)
            .await?;
        ensure!(profile.bio == a.text(0), "B reads {:?}", profile.bio);
        Ok(())
    })
}

// The grey lines of a group.

/// What A did is told in A's chat, and in B's. A name the words cannot know
/// is "…" in them.
pub async fn tells(w: &mut World, a: Args, both: bool) -> Result<()> {
    let (chat, words) = (group(&a, 0), a.text(1));
    let (start, end) = words.split_once('…').unwrap_or((words, ""));
    let line_in = |page: &[Message], own: bool| -> Result<()> {
        let lines = page.iter().filter(|message| message.service.is_some());
        let lines: Vec<_> = lines.map(|line| (line.outgoing, &line.text)).collect();
        let told = lines.iter().any(|(outgoing, text)| {
            *outgoing == own
                && text.starts_with("You ") == own
                && text.contains(start)
                && text.ends_with(end)
        });
        ensure!(told, "no line says {words:?}, only {lines:?}");
        Ok(())
    };
    eventually!(HEARD, {
        let id = w.a_chat(&chat).await?;
        line_in(&w.history(&id).await?, true).context("A's chat")
    })?;
    if both {
        eventually!(HEARD, {
            line_in(&w.b_messages(&chat).await?, false).context("B's chat")
        })?;
    }
    Ok(())
}

// Restricting and banning.

pub async fn silences(w: &mut World, a: Args) -> Result<()> {
    let role = Role::Restricted {
        refused: MemberRight::SENDING.to_vec(),
        until: 0,
    };
    set_role(w, &group(&a, 0), role).await
}

pub async fn bans(w: &mut World, a: Args) -> Result<()> {
    set_role(w, &group(&a, 0), Role::Banned { until: 0 }).await
}

/// As the page does it: a banned one is made a member again, which lets them
/// in but does not bring them back.
pub async fn lifts_ban(w: &mut World, a: Args) -> Result<()> {
    set_role(w, &group(&a, 0), Role::Member).await
}

pub async fn adds_b(w: &mut World, a: Args) -> Result<()> {
    let chat = group(&a, 0);
    let user = b_user(w).await?;
    let id = w.a_chat(&chat).await?;
    joins(w)?.add_member(&w.aid, &id, &user).await?;
    eventually!(HEARD, { w.b_chat(&chat).await })?;
    Ok(())
}

pub async fn lists_b(w: &mut World, a: Args, banned: bool) -> Result<()> {
    let user = b_user(w).await?;
    let id = w.a_chat(&group(&a, 0)).await?;
    let filter = if banned {
        MemberFilter::Banned
    } else {
        MemberFilter::Restricted
    };
    eventually!(HEARD, {
        let page = has(w.a.members_of(), "members")?
            .members(&w.aid, &id, filter, "", None)
            .await?;
        let b = page.members.iter().find(|m| is_b(w, m, &user));
        let role = &b.ok_or_else(|| anyhow!("B is not among them"))?.role;
        let right = match role {
            Role::Banned { .. } => banned,
            Role::Restricted { refused, .. } => {
                !banned && MemberRight::SENDING.iter().all(|r| refused.contains(r))
            }
            _ => false,
        };
        ensure!(right, "B is {role:?}");
        Ok(())
    })
}

async fn b_rule(w: &World, chat: &ChatRef) -> Result<WriteRule> {
    let b = &w.b_other;
    let id = w.b_chat(chat).await?;
    Ok(has(b.network.write_rules(), "writeRules")?
        .write_rule(&b.id, &id)
        .await?)
}

/// B's account knows it, and the network takes nothing from it.
pub async fn b_cannot_write(w: &mut World, a: Args) -> Result<()> {
    let chat = group(&a, 0);
    eventually!(HEARD, {
        let rule = b_rule(w, &chat).await?;
        ensure!(rule.closed.is_some(), "B's rule is {rule:?}");
        Ok(())
    })?;
    let b = &w.b_other;
    let id = w.b_chat(&chat).await?;
    let sent = b
        .network
        .send_message(&b.id, &id, &w.tag("refused"), None, &SendOptions::default())
        .await;
    ensure!(
        super::rights::refused(sent),
        "the network took a message all the same"
    );
    Ok(())
}

pub async fn b_can_write(w: &mut World, a: Args) -> Result<()> {
    let chat = group(&a, 0);
    eventually!(HEARD, {
        let rule = b_rule(w, &chat).await?;
        ensure!(rule.closed.is_none(), "B's rule is {rule:?}");
        Ok(())
    })
}

pub async fn b_stays_out(w: &mut World, a: Args) -> Result<()> {
    let id = w.a_chat(&group(&a, 0)).await?;
    let link = joins(w)?.invite_link(&w.aid, &id).await?;
    let b = &w.b_other;
    let joined = has(b.network.joining(), "join")?
        .join_by_invite(&b.id, &link)
        .await;
    ensure!(joined.is_err(), "the link let B in: {joined:?}");
    Ok(())
}

// A part of the history.

fn named<'a>(w: &World, page: &'a [Message], text: &str) -> Option<&'a Message> {
    let mut shown = page.iter().filter(|message| !message.deleted);
    shown.find(|message| w.is(&message.text, text))
}

/// Clears the second a message was sent in: the page asks for whole days,
/// and today's is all a new group has.
pub async fn clears_time_of(w: &mut World, a: Args) -> Result<()> {
    let id = w.a_chat(&group(&a, 1)).await?;
    let clears = has(w.a.clears_history(), "clearHistory")?;
    let rule = clears.clear_rule(&w.aid, &id).await?;
    ensure!(rule.own && rule.days, "A may not clear a part: {rule:?}");
    let page = w.history(&id).await?;
    let message = named(w, &page, a.text(0));
    let at = i64::from(message.context("A does not have the message")?.date);
    clears.clear_history(&w.aid, &id, at, at, false).await?;
    Ok(())
}

pub async fn part_is_gone(w: &mut World, a: Args) -> Result<()> {
    let id = w.a_chat(&group(&a, 0)).await?;
    eventually!(HEARD, {
        let page = w.history(&id).await?;
        ensure!(named(w, &page, a.text(1)).is_some(), "both are gone");
        ensure!(named(w, &page, a.text(2)).is_none(), "A still has it");
        Ok(())
    })
}

pub async fn b_has_both(w: &mut World, a: Args) -> Result<()> {
    let page = w.b_messages(&group(&a, 2)).await?;
    for text in [a.text(0), a.text(1)] {
        ensure!(named(w, &page, text).is_some(), "B has no {text:?}");
    }
    Ok(())
}

// Several groups at once: one call each, as the page does it.

pub async fn marks_read(w: &mut World, a: Args) -> Result<()> {
    let marks = has(w.a.mark_unread(), "markUnread")?;
    for at in [0, 1] {
        let id = w.a_chat(&group(&a, at)).await?;
        marks.set_chat_read(&w.aid, &id, true).await?;
    }
    Ok(())
}

pub async fn mutes_groups(w: &mut World, a: Args) -> Result<()> {
    let mute = has(w.a.mute(), "mute")?;
    for at in [0, 1] {
        let id = w.a_chat(&group(&a, at)).await?;
        mute.set_muted(&w.aid, &id, true).await?;
    }
    Ok(())
}

pub async fn have_unread(w: &mut World, a: Args, some: bool) -> Result<()> {
    eventually!(HEARD, {
        for at in [0, 1] {
            let row = w.row(&group(&a, at)).await?;
            ensure!(
                (row.unread > 0) == some,
                "{:?} has {} unread",
                a.text(at),
                row.unread
            );
        }
        Ok(())
    })
}

// A topic.

pub async fn mutes_topic(w: &mut World, a: Args) -> Result<()> {
    let (id, known) = topic(w, a.text(0), a.text(1)).await?;
    ensure!(!known.muted, "it is muted already");
    has(w.a.forums(), "forums")?
        .set_topic_muted(&w.aid, &id, known.info.id, true)
        .await?;
    Ok(())
}

pub async fn topic_is_muted(w: &mut World, a: Args) -> Result<()> {
    eventually!(HEARD, {
        let (id, known) = topic(w, a.text(0), a.text(1)).await?;
        ensure!(known.muted, "it is not muted");
        ensure!(!w.row_of(&id).await?.muted, "the whole forum is muted");
        Ok(())
    })
}

pub async fn gives_icon(w: &mut World, a: Args) -> Result<()> {
    let (id, known) = topic(w, a.text(0), a.text(1)).await?;
    let forums = has(w.a.forums(), "forums")?;
    let icons = forums.topic_icons(&w.aid).await?;
    let icon = icons.into_iter().find(|icon| icon.id != known.info.emoji);
    let icon = icon.context("the network has no icons for topics")?.id;
    forums
        .edit_topic(
            &w.aid,
            &id,
            known.info.id,
            &known.info.name,
            Some(icon.as_str()),
        )
        .await?;
    w.room.icon = Some(icon);
    Ok(())
}

pub async fn has_icon(w: &mut World, a: Args) -> Result<()> {
    let icon = w.room.icon.clone();
    let icon = icon.context("A chose no icon in this scenario")?;
    eventually!(HEARD, {
        let (_, known) = topic(w, a.text(0), a.text(1)).await?;
        ensure!(
            known.info.emoji == icon,
            "its icon is {:?}",
            known.info.emoji
        );
        Ok(())
    })
}

// A public channel of B's.

/// Its chat and newest post, as an account has them.
async fn newest_post(w: &World, at_b: bool, alias: &str) -> Result<(String, Message)> {
    let (network, id, chat) = if at_b {
        let chat = w.b_chat(&ChatRef::Channel(alias.to_owned())).await?;
        (&w.b_other.network, &w.b_other.id, chat)
    } else {
        (&w.a, &w.aid, super::a::channel_id(w, alias).await?)
    };
    let posts = network.messages(id, &chat, None).await?;
    let newest = posts.into_iter().rev().find(|post| post.service.is_none());
    Ok((chat, newest.context("the channel has no posts")?))
}

pub async fn reacts_to_post(w: &mut World, a: Args) -> Result<()> {
    let (chat, post) = newest_post(w, false, a.text(0)).await?;
    w.a.react(&w.aid, &chat, &post.id, a.text(1), true).await?;
    Ok(())
}

/// Who reacted in a channel is told to nobody: B sees the count alone.
pub async fn post_has_reaction(w: &mut World, a: Args) -> Result<()> {
    for at_b in [false, true] {
        eventually!(HEARD, {
            let (_, post) = newest_post(w, at_b, a.text(0)).await?;
            let there = post
                .reactions
                .iter()
                .any(|one| one.emoji == a.text(1) && one.count > 0);
            ensure!(there, "it has {:?} (at B: {at_b})", post.reactions);
            Ok(())
        })?;
    }
    Ok(())
}
