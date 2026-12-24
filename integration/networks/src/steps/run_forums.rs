//! Forums made and run from the app (`scenarios/run-forums.feature`), and
//! what only the network itself can show of them
//! (`scenarios/live-only/run-forums.feature`). All of it in the run's one
//! forum (`crate::servers`), which the run takes down at its end.

use std::time::Duration;

use anyhow::{anyhow, ensure, Context as _, Result};
use crm_chat_core::{ForumTopic, MemberRight, NewTopic, SendOptions, TopicKind};
use crm_chat_network::{Moderation, Network, RunForums};

use super::rooms::{has, topic, HEARD};
use super::Args;
use crate::eventually;
use crate::sentence::ChatRef;
use crate::world::{topic_id, World};

/// Between two changes of a forum.
const PAUSE: Duration = Duration::from_secs(3);

fn runs(w: &World) -> Result<&dyn RunForums> {
    has(w.a.run_forums(), "runForums")
}

async fn forum(w: &World, name: &str) -> Result<String> {
    w.a_chat(&ChatRef::Group(name.to_owned())).await
}

pub async fn made(w: &mut World, a: Args) -> Result<()> {
    if !w.online {
        w.come_online(false).await?;
    }
    let run = w.run.clone();
    run.servers.ensure(&run, a.text(0)).await
}

/// `A makes the topic … for messages`, or for posts. One of that name an
/// earlier run left goes first.
pub async fn makes(w: &mut World, a: Args, kind: TopicKind) -> Result<()> {
    let (name, id) = (a.text(0), forum(w, a.text(1)).await?);
    if let Ok((_, old)) = topic(w, name, a.text(1)).await {
        runs(w)?.delete_topic(&w.aid, &id, old.info.id).await?;
        tokio::time::sleep(PAUSE).await;
    }
    let new = NewTopic {
        name: name.to_owned(),
        kind,
        group: String::new(),
    };
    let made = runs(w)?.new_topic(&w.aid, &id, &new).await?;
    ensure!(
        made.posts == (kind == TopicKind::Posts),
        "it was made as {made:?}"
    );
    tokio::time::sleep(PAUSE).await;
    Ok(())
}

pub async fn deletes(w: &mut World, a: Args) -> Result<()> {
    let (id, known) = topic(w, a.text(0), a.text(1)).await?;
    runs(w)?.delete_topic(&w.aid, &id, known.info.id).await?;
    Ok(())
}

pub async fn has_no(w: &mut World, a: Args) -> Result<()> {
    let id = forum(w, a.text(0)).await?;
    eventually!(HEARD, {
        let page = has(w.a.forums(), "forums")?
            .forum_topics(&w.aid, &id, None)
            .await?;
        let there = page.topics.iter().any(|t| same(&t.info.name, a.text(1)));
        ensure!(!there, "the topic is still there");
        Ok(())
    })
}

fn same(is: &str, wanted: &str) -> bool {
    crate::world::same_topic(is, wanted)
}

pub async fn makes_group(w: &mut World, a: Args) -> Result<()> {
    let id = forum(w, a.text(1)).await?;
    let made = runs(w)?.new_topic_group(&w.aid, &id, a.text(0)).await?;
    ensure!(made.name == a.text(0), "it is {made:?}");
    Ok(())
}

pub async fn deletes_group(w: &mut World, a: Args) -> Result<()> {
    let id = forum(w, a.text(1)).await?;
    let known = runs(w)?.topic_groups(&w.aid, &id).await?;
    for group in known.iter().filter(|group| group.name == a.text(0)) {
        runs(w)?.delete_topic_group(&w.aid, &id, &group.id).await?;
    }
    Ok(())
}

pub async fn has_group(w: &mut World, a: Args, there: bool) -> Result<()> {
    let id = forum(w, a.text(0)).await?;
    eventually!(HEARD, {
        let known = runs(w)?.topic_groups(&w.aid, &id).await?;
        let named = known.iter().any(|group| group.name == a.text(1));
        ensure!(named == there, "its groups of topics are {known:?}");
        Ok(())
    })
}

// Coming in.

pub async fn invites(w: &mut World, _: Args) -> Result<()> {
    let run = w.run.clone();
    w.room.link = Some(run.servers.invite(&run).await?);
    Ok(())
}

pub async fn b_comes_in(w: &mut World, _: Args) -> Result<()> {
    let run = w.run.clone();
    run.servers.let_b_in(&run).await
}

pub async fn b_is_in(w: &mut World, a: Args) -> Result<()> {
    let chat = ChatRef::Group(a.text(0).to_owned());
    eventually!(HEARD, { w.b_chat(&chat).await })?;
    Ok(())
}

// Only on the network itself.

/// The chat of a post: a topic of the forum, listed in the topic it is in.
async fn post(network: &dyn Network, id: &str, within: &str, name: &str) -> Result<String> {
    let page = has(network.forums(), "forums")?
        .forum_topics(id, within, None)
        .await?;
    let named: Vec<_> = page.topics.iter().map(|t| t.info.name.clone()).collect();
    let post = page.topics.into_iter().find(|t| t.info.name == name);
    let post = post.ok_or_else(|| anyhow!("no post {name:?} among {named:?}"))?;
    let (forum, _) = within
        .rsplit_once('~')
        .context("the topic of posts has no forum")?;
    Ok(format!("{forum}~t{}", post.info.id))
}

fn within(a: &Args, at: usize) -> ChatRef {
    ChatRef::Topic {
        topic: a.text(at).to_owned(),
        forum: a.text(at + 1).to_owned(),
    }
}

/// `B answers … in the post … of the topic … of the forum …`
pub async fn b_answers(w: &mut World, a: Args) -> Result<()> {
    let name = w.tag(a.text(1));
    let topic = eventually!(HEARD, { w.b_chat(&within(&a, 2)).await })?;
    let b = &w.b_other;
    let chat = eventually!(HEARD, {
        post(b.network.as_ref(), &b.id, &topic, &name).await
    })?;
    let text = w.tag(a.text(0));
    b.network
        .send_message(&b.id, &chat, &text, None, &SendOptions::default())
        .await?;
    Ok(())
}

/// `A reads … in the post … of the topic … of the forum …`
pub async fn a_reads(w: &mut World, a: Args) -> Result<()> {
    let name = w.tag(a.text(1));
    let topic = w.a_chat(&within(&a, 2)).await?;
    eventually!(HEARD, {
        let chat = post(w.a.as_ref(), &w.aid, &topic, &name).await?;
        let page = w.a.messages(&w.aid, &chat, None).await?;
        ensure!(
            page.iter().any(|message| w.is(&message.text, a.text(0))),
            "it has {:?}",
            page.iter().map(|m| &m.text).collect::<Vec<_>>()
        );
        Ok(())
    })
}

async fn known(w: &World, chat: &ChatRef) -> Result<(String, ForumTopic)> {
    let ChatRef::Topic { topic: name, forum } = chat else {
        return Err(anyhow!("{chat:?} is no topic"));
    };
    let (id, known) = topic(w, name, forum).await?;
    Ok((format!("{id}~t{}", known.info.id), known))
}

/// The page draws its line before the first message after `read_inbox`.
pub async fn opens_at(w: &mut World, a: Args) -> Result<()> {
    let chat = within(&a, 0);
    eventually!(HEARD, {
        let (id, topic) = known(w, &chat).await?;
        ensure!(topic.unread > 0, "nothing is unread");
        ensure!(
            !topic.read_inbox.is_empty(),
            "how far it is read is not said"
        );
        let page = w.a.messages(&w.aid, &id, None).await?;
        let read: u64 = topic.read_inbox.parse()?;
        let first = page.iter().find(|message| {
            !message.outgoing && message.id.parse::<u64>().is_ok_and(|id| id > read)
        });
        let first = first.ok_or_else(|| anyhow!("nothing is past {read}"))?;
        ensure!(
            w.is(&first.text, a.text(2)),
            "the first unread is {:?}",
            first.text
        );
        Ok(())
    })
}

fn moderates(w: &World) -> Result<&dyn Moderation> {
    has(w.a.moderation(), "moderation")
}

/// `A lets nobody write in the topic …`, or everyone again.
pub async fn closes(w: &mut World, a: Args, closed: bool) -> Result<()> {
    let id = w.a_chat(&within(&a, 0)).await?;
    let rules = moderates(w)?.group_rules(&w.aid, &id).await?;
    let mut refused = rules.refused;
    refused.retain(|right| *right != MemberRight::Text);
    if closed {
        refused.push(MemberRight::Text);
    }
    moderates(w)?.set_refused(&w.aid, &id, &refused).await?;
    Ok(())
}

pub async fn b_may_write(w: &mut World, a: Args, may: bool) -> Result<()> {
    let chat = within(&a, 0);
    eventually!(HEARD, {
        let id = w.b_chat(&chat).await?;
        let b = &w.b_other;
        let rule = has(b.network.write_rules(), "writeRules")?
            .write_rule(&b.id, &id)
            .await?;
        ensure!(rule.closed.is_none() == may, "B's rule is {rule:?}");
        Ok(())
    })
}

/// Slow mode of so many seconds, 0: none.
pub async fn slows(w: &mut World, a: Args) -> Result<()> {
    let id = w.a_chat(&within(&a, 1)).await?;
    let seconds = i32::try_from(a.n(0)?)?;
    moderates(w)?.set_slow_mode(&w.aid, &id, seconds).await?;
    let chat = within(&a, 1);
    eventually!(HEARD, {
        let id = w.b_chat(&chat).await?;
        let b = &w.b_other;
        let rule = has(b.network.write_rules(), "writeRules")?
            .write_rule(&b.id, &id)
            .await?;
        ensure!(rule.slow == seconds, "B's rule is {rule:?}");
        Ok(())
    })
}

/// B's side has the topic the forum has at A.
pub async fn b_has_topic(w: &mut World, a: Args) -> Result<()> {
    let b = &w.b_other;
    let chat = ChatRef::Group(a.text(0).to_owned());
    eventually!(HEARD, {
        let id = w.b_chat(&chat).await?;
        topic_id(b.network.as_ref(), &b.id, &id, a.text(1)).await
    })?;
    Ok(())
}
