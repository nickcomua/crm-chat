//! What A finds again outside its chats and sets for itself
//! (`scenarios/found.feature`): mentions, kept messages, the own status,
//! notes on people, what a chat tells of, threads, and invites.

use anyhow::{anyhow, bail, ensure, Context as _, Result};
use crm_chat_core::{
    LinkTarget, NewEvent, NewThread, NotedPage, NoticeLevel, OwnStatus, PlannedEvent, StatusKind,
};
use crm_chat_network::{
    GroupEvents, KeptMessages, MentionsInbox, Mute, Network, OnlineStatus, OwnNames, PersonNotes,
};

use super::people::known_b;
use super::Args;
use crate::sentence::ChatRef;
use crate::world::{topic_id, World};
use crate::{check, eventually};

/// Pages of a list looked through for one message.
const PAGES: usize = 4;

/// The lists of messages out of their chats.
#[derive(Debug, Clone, Copy)]
pub enum List {
    Mentions,
    Kept,
}

fn mentions(w: &World) -> Result<&dyn MentionsInbox> {
    w.a.mentions_inbox()
        .ok_or_else(|| anyhow!("the network lists no mentions"))
}

fn kept(w: &World) -> Result<&dyn KeptMessages> {
    w.a.kept()
        .ok_or_else(|| anyhow!("the network keeps no messages"))
}

fn notes(w: &World) -> Result<&dyn PersonNotes> {
    w.a.person_notes()
        .ok_or_else(|| anyhow!("the network has no notes on people"))
}

fn names(w: &World) -> Result<&dyn OwnNames> {
    w.a.own_names()
        .ok_or_else(|| anyhow!("the network has one name for an account"))
}

fn status(w: &World) -> Result<&dyn OnlineStatus> {
    w.a.online_status()
        .ok_or_else(|| anyhow!("the network has no status"))
}

fn mute(w: &World) -> Result<&dyn Mute> {
    w.a.mute()
        .ok_or_else(|| anyhow!("the network mutes no chat"))
}

async fn page(w: &World, list: List, from: Option<&str>) -> Result<NotedPage> {
    Ok(match list {
        List::Mentions => mentions(w)?.mentions_of_me(&w.aid, from).await?,
        List::Kept => kept(w)?.kept_messages(&w.aid, from).await?,
    })
}

/// The chat and id of the message `a` names, in a list.
async fn listed(w: &World, a: &Args, list: List) -> Result<Option<(String, String)>> {
    let (_, wanted) = w.find(&a.msg(0)?).await?;
    let mut from = None;
    for _ in 0..PAGES {
        let found = page(w, list, from.as_deref()).await?;
        if let Some(one) = found
            .messages
            .iter()
            .find(|one| one.message.id == wanted.id)
        {
            return Ok(Some((one.chat_id.clone(), one.message.id.clone())));
        }
        match found.next {
            Some(next) => from = Some(next),
            None => break,
        }
    }
    Ok(None)
}

pub async fn is_listed(w: &mut World, a: Args, list: List) -> Result<()> {
    eventually!(a.bound(), {
        ensure!(
            listed(w, &a, list).await?.is_some(),
            "{} is not in {list:?}",
            a.text(0)
        );
        Ok(())
    })
}

pub async fn is_not_listed(w: &mut World, a: Args, list: List) -> Result<()> {
    check!(true, a.bound(), {
        ensure!(
            listed(w, &a, list).await?.is_none(),
            "{} is in {list:?}",
            a.text(0)
        );
        Ok(())
    })
}

pub async fn drops(w: &mut World, a: Args, list: List) -> Result<()> {
    let found = listed(w, &a, list).await?;
    let (chat, message) = found.ok_or_else(|| anyhow!("{} is not in {list:?}", a.text(0)))?;
    match list {
        List::Mentions => mentions(w)?.drop_mention(&w.aid, &message).await?,
        List::Kept => {
            kept(w)?
                .keep_message(&w.aid, &chat, &message, false)
                .await?;
        }
    }
    Ok(())
}

pub async fn keeps(w: &mut World, a: Args) -> Result<()> {
    let (chat, message) = w.find_arrived(&a.msg(0)?).await?;
    kept(w)?
        .keep_message(&w.aid, &chat, &message.id, true)
        .await?;
    Ok(())
}

fn kind(word: &str) -> Result<StatusKind> {
    Ok(match word {
        "online" => StatusKind::Online,
        "away" => StatusKind::Away,
        "busy" => StatusKind::Busy,
        "hidden" => StatusKind::Hidden,
        other => bail!("no status is called {other:?}"),
    })
}

pub async fn sets_status(w: &mut World, a: Args) -> Result<()> {
    let wanted = OwnStatus {
        kind: kind(a.text(0))?,
        text: a.text(1).to_owned(),
    };
    if !wanted.text.is_empty() {
        let before = status(w)?.own_status(&w.aid).await?;
        ensure!(
            before.text.is_empty() || before.text == wanted.text,
            "A has words of its own beside its status; the scenario would lose them"
        );
        println!("  A was shown as {:?} before", before.kind);
    }
    status(w)?.set_own_status(&w.aid, &wanted).await?;
    Ok(())
}

pub async fn has_status(w: &mut World, a: Args) -> Result<()> {
    let wanted = kind(a.text(0))?;
    eventually!(a.bound(), {
        let own = status(w)?.own_status(&w.aid).await?;
        ensure!(
            own.kind == wanted && own.text == a.text(1),
            "A is {:?} with {:?}",
            own.kind,
            own.text
        );
        Ok(())
    })
}

pub async fn sets_own_note(w: &mut World, a: Args) -> Result<()> {
    let wanted = OwnStatus {
        text: a.text(0).to_owned(),
        ..OwnStatus::default()
    };
    status(w)?.set_own_status(&w.aid, &wanted).await?;
    Ok(())
}

/// A note that does not read as it should is taken away before the scenario
/// fails: the steps that would do it no longer run.
pub async fn has_own_note(w: &mut World, a: Args) -> Result<()> {
    let read: Result<()> = eventually!(a.bound(), {
        let own = status(w)?.own_status(&w.aid).await?;
        ensure!(own.text == a.text(0), "A's note is {:?}", own.text);
        Ok(())
    });
    if read.is_err() && !a.text(0).is_empty() {
        let none = OwnStatus::default();
        if let Err(error) = status(w)?.set_own_status(&w.aid, &none).await {
            return read.context(format!("and the note may still be there: {error}"));
        }
    }
    read
}

pub async fn writes_note(w: &mut World, a: Args) -> Result<()> {
    let b = known_b(w).await?;
    if !a.text(0).is_empty() {
        let before = notes(w)?.person_note(&w.aid, &b.user).await?;
        ensure!(
            before.is_empty(),
            "A has a note on B already; the scenario would lose it"
        );
    }
    notes(w)?
        .set_person_note(&w.aid, &b.user, a.text(0))
        .await?;
    Ok(())
}

pub async fn note_reads(w: &mut World, a: Args) -> Result<()> {
    let b = known_b(w).await?;
    eventually!(a.bound(), {
        let note = notes(w)?.person_note(&w.aid, &b.user).await?;
        ensure!(note == a.text(0), "the note is {note:?}");
        Ok(())
    })
}

pub async fn takes_name(w: &mut World, a: Args) -> Result<()> {
    let chat = w.a_chat(&ChatRef::Group(a.text(1).to_owned())).await?;
    names(w)?.set_own_name_in(&w.aid, &chat, a.text(0)).await?;
    Ok(())
}

pub async fn has_name(w: &mut World, a: Args) -> Result<()> {
    let chat = w.a_chat(&ChatRef::Group(a.text(0).to_owned())).await?;
    eventually!(a.bound(), {
        let name = names(w)?.own_name_in(&w.aid, &chat).await?;
        ensure!(name == a.text(1), "A is called {name:?} there");
        Ok(())
    })
}

pub async fn sets_level(w: &mut World, a: Args, level: NoticeLevel) -> Result<()> {
    let chat = w.a_chat(&a.chat(0)?).await?;
    mute(w)?.set_notice_level(&w.aid, &chat, level).await?;
    Ok(())
}

pub async fn has_level(w: &mut World, a: Args, level: NoticeLevel) -> Result<()> {
    let chat = w.a_chat(&a.chat(0)?).await?;
    eventually!(a.bound(), {
        let now = mute(w)?.notice_level(&w.aid, &chat).await?;
        ensure!(now == level, "{} tells of {now:?}", a.text(0));
        Ok(())
    })
}

pub async fn mutes_an_hour(w: &mut World, a: Args) -> Result<()> {
    let chat = w.a_chat(&a.chat(0)?).await?;
    mute(w)?.mute_for(&w.aid, &chat, 60 * 60).await?;
    Ok(())
}

/// A mutes a chat for as long as a run can wait for.
pub async fn mutes_for_seconds(w: &mut World, a: Args) -> Result<()> {
    let chat = w.a_chat(&a.chat(0)?).await?;
    let seconds = a.n(1)?.try_into()?;
    mute(w)?.mute_for(&w.aid, &chat, seconds).await?;
    Ok(())
}

fn events(network: &dyn Network) -> Result<&dyn GroupEvents> {
    network
        .events()
        .ok_or_else(|| anyhow!("the network's groups plan nothing"))
}

/// A starts it in an hour, and it ends an hour later: an event left behind
/// by a run is soon over.
pub async fn plans(w: &mut World, a: Args) -> Result<()> {
    let chat = w.a_chat(&ChatRef::Group(a.text(2).to_owned())).await?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_secs();
    let start = i32::try_from(now)? + 3600;
    let event = NewEvent {
        title: w.tag(a.text(0)),
        description: "Made by a test".into(),
        place: a.text(1).to_owned(),
        start,
        end: Some(start + 3600),
    };
    events(w.a.as_ref())?
        .make_event(&w.aid, &chat, &event)
        .await?;
    Ok(())
}

async fn plan(w: &World, group: &str, title: &str) -> Result<PlannedEvent> {
    let chat = w.a_chat(&ChatRef::Group(group.to_owned())).await?;
    let plans = events(w.a.as_ref())?.group_events(&w.aid, &chat).await?;
    let wanted = w.tag(title);
    plans
        .into_iter()
        .find(|plan| plan.title == wanted)
        .ok_or_else(|| anyhow!("{title:?} is not planned there"))
}

pub async fn is_planned(w: &mut World, a: Args) -> Result<()> {
    eventually!(a.bound(), {
        let plan = plan(w, a.text(0), a.text(1)).await?;
        ensure!(plan.place == a.text(2), "it is at {:?}", plan.place);
        ensure!(!plan.on && plan.end.is_some(), "it is at another time");
        Ok(())
    })
}

pub async fn b_finds_plan(w: &mut World, a: Args) -> Result<()> {
    let group = ChatRef::Group(a.text(1).to_owned());
    let wanted = w.tag(a.text(0));
    eventually!(a.bound(), {
        let chat = w.b_chat(&group).await?;
        let plans = events(w.b_other.network.as_ref())?
            .group_events(&w.b_other.id, &chat)
            .await?;
        ensure!(
            plans.iter().any(|plan| plan.title == wanted),
            "B does not find it"
        );
        Ok(())
    })
}

pub async fn comes(w: &mut World, a: Args, come: bool) -> Result<()> {
    let plan = plan(w, a.text(1), a.text(0)).await?;
    let chat = w.a_chat(&ChatRef::Group(a.text(1).to_owned())).await?;
    events(w.a.as_ref())?
        .join_event(&w.aid, &chat, &plan.id, come)
        .await?;
    Ok(())
}

pub async fn is_coming(w: &mut World, a: Args, come: bool) -> Result<()> {
    eventually!(a.bound(), {
        let plan = plan(w, a.text(1), a.text(0)).await?;
        ensure!(plan.mine == come, "A's answer is {}", plan.mine);
        ensure!(!come || plan.coming > 0, "nobody is counted");
        Ok(())
    })
}

pub async fn starts_thread(w: &mut World, a: Args) -> Result<()> {
    let chat = w.a_chat(&a.chat(1)?).await?;
    let forums =
        w.a.forums()
            .ok_or_else(|| anyhow!("the network has no forums"))?;
    let thread = NewThread {
        // Its own name in each run: threads of earlier runs stay.
        name: w.tag(a.text(0)),
        message: None,
        text: a.text(2).to_owned(),
    };
    forums.start_thread(&w.aid, &chat, &thread).await?;
    Ok(())
}

pub async fn has_thread(w: &mut World, a: Args) -> Result<()> {
    let forum = w.a_chat(&ChatRef::Group(a.text(0).to_owned())).await?;
    let name = w.tag(a.text(1));
    eventually!(a.bound(), {
        topic_id(w.a.as_ref(), &w.aid, &forum, &name).await?;
        Ok(())
    })
}

/// B makes the invite; A only looks at it (it is in the server).
pub async fn opens_invite(w: &mut World, a: Args) -> Result<()> {
    let forum = ChatRef::Group(a.text(0).to_owned());
    let b_forum = w.b_chat(&forum).await?;
    let b_joining = w
        .b_other
        .network
        .joining()
        .ok_or_else(|| anyhow!("the network has no invites"))?;
    let link = b_joining.invite_link(&w.b_other.id, &b_forum).await?;
    let joining =
        w.a.joining()
            .ok_or_else(|| anyhow!("the network has no invites"))?;
    w.link = Some(
        joining
            .open_link(&w.aid, &link)
            .await
            .map_err(|error| error.to_string()),
    );
    Ok(())
}

pub async fn invite_leads(w: &mut World, a: Args) -> Result<()> {
    let wanted = w.alias(a.text(0));
    match &w.link {
        Some(Ok(LinkTarget::Invite { invite, .. })) => {
            ensure!(
                invite.title == wanted,
                "the invite leads to {:?}",
                invite.title
            );
            Ok(())
        }
        Some(other) => bail!("the link opened {other:?}"),
        None => bail!("A opened no link"),
    }
}
