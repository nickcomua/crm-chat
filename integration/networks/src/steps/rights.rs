//! What may be written where (`scenarios/rights.feature`): B, who owns the
//! channel or group, changes A's rights through `moderation`; A reads them
//! through `writeRules`, and the network must refuse what they refuse.

use std::time::Duration;

use anyhow::{anyhow, ensure, Context as _, Result};
use crm_chat_core::{AdminRight, MemberRight, Message, Role, SendOptions, Sending, WriteRule};
use crm_chat_network::Moderation;

use super::Args;
use crate::eventually;
use crate::sentence::{ChatRef, Kind};
use crate::world::World;

/// How long A's client may take to hear of its new rights.
const HEARD: Duration = Duration::from_secs(30);

fn b_runs(w: &World) -> Result<&dyn Moderation> {
    w.b_other
        .network
        .moderation()
        .ok_or_else(|| anyhow!("the network has no moderation"))
}

async fn rule(w: &World, chat: &ChatRef) -> Result<WriteRule> {
    let id = w.a_chat(chat).await?;
    let rules =
        w.a.write_rules()
            .ok_or_else(|| anyhow!("the network has no writeRules"))?;
    Ok(rules.write_rule(&w.aid, &id).await?)
}

/// `B makes A an admin … who may post` / `… a plain member of …`.
pub async fn role(w: &mut World, a: Args, admin: bool) -> Result<()> {
    let chat = ChatRef::Channel(a.text(0).to_owned());
    let a_user =
        w.a.group_admin()
            .ok_or_else(|| anyhow!("the network has no groupAdmin"))?
            .own_user_id(&w.aid)
            .await
            .context("A's user id")?;
    let b_chat = w.b_chat(&chat).await?;
    let role = if admin {
        Role::Admin {
            rights: vec![AdminRight::Post],
        }
    } else {
        Role::Member
    };
    b_runs(w)?
        .set_role(&w.b_other.id, &b_chat, &a_user, role)
        .await?;
    eventually!(HEARD, {
        let rule = rule(w, &chat).await?;
        ensure!(rule.closed.is_none() == admin, "A's rule is {rule:?}");
        Ok(())
    })
}

/// A group B made, so that its rights bind A.
pub async fn in_bs_group(w: &mut World, a: Args) -> Result<()> {
    let run = w.run.clone();
    run.groups.ensure_of_b(&run, a.text(0)).await?;
    Ok(())
}

pub async fn refuses(w: &mut World, a: Args, refused: &[MemberRight]) -> Result<()> {
    let chat = ChatRef::Group(a.text(0).to_owned());
    let b_chat = w.b_chat(&chat).await?;
    b_runs(w)?
        .set_refused(&w.b_other.id, &b_chat, refused)
        .await?;
    eventually!(HEARD, {
        let rule = rule(w, &chat).await?;
        let taken = MemberRight::SENDING
            .iter()
            .all(|kind| rule.refused.contains(kind) == refused.contains(kind));
        ensure!(taken, "A's rule is {rule:?}");
        Ok(())
    })
}

pub async fn slow(w: &mut World, a: Args) -> Result<()> {
    let seconds = i32::try_from(a.n(0)?)?;
    let chat = ChatRef::Group(a.text(1).to_owned());
    let b_chat = w.b_chat(&chat).await?;
    b_runs(w)?
        .set_slow_mode(&w.b_other.id, &b_chat, seconds)
        .await?;
    // A small group may have become another chat with this.
    eventually!(HEARD, {
        let id = w.a_chat(&chat).await?;
        let rule = rule(w, &chat).await?;
        ensure!(
            rule.slow == seconds,
            "A's rule in {id} is {rule:?}; B changed {b_chat}"
        );
        Ok(())
    })
}

/// Whether a message was not taken: said at once, or shown in its row.
pub(super) fn refused<E>(sent: std::result::Result<Message, E>) -> bool {
    sent.map_or(true, |message| {
        matches!(message.sending, Some(Sending::Failed { .. }))
    })
}

pub async fn cannot_write(w: &mut World, a: Args) -> Result<()> {
    let chat = ChatRef::Group(a.text(0).to_owned());
    eventually!(a.bound(), {
        let rule = rule(w, &chat).await?;
        ensure!(rule.closed.is_some(), "A may write: {rule:?}");
        Ok(())
    })?;
    // The chat's row says it too, before the chat is opened.
    let id = w.a_chat(&chat).await?;
    let row = w.row_of(&id).await?;
    ensure!(row.closed.is_some(), "the chat's row says A may write");
    let sent =
        w.a.send_message(
            &w.aid,
            &id,
            &w.tag("refused"),
            None,
            &SendOptions::default(),
        )
        .await;
    ensure!(refused(sent), "the network took a message all the same");
    tokio::time::sleep(Duration::from_secs(10)).await;
    let came = w.b_messages(&chat).await?;
    ensure!(
        !came.iter().any(|message| w.is(&message.text, "refused")),
        "B has the message A may not write"
    );
    Ok(())
}

pub async fn cannot_send(w: &mut World, a: Args) -> Result<()> {
    let right = match Kind::parse(a.text(0))? {
        Kind::Photo => MemberRight::Photos,
        other => return Err(anyhow!("no right is known for {other:?}")),
    };
    let rule = rule(w, &a.chat(1)?).await?;
    ensure!(rule.closed.is_none(), "A may write nothing: {rule:?}");
    ensure!(rule.refused.contains(&right), "A's rule is {rule:?}");
    Ok(())
}

pub async fn waits(w: &mut World, a: Args, waits: bool) -> Result<()> {
    let chat = ChatRef::Group(a.text(0).to_owned());
    eventually!(a.bound(), {
        let rule = rule(w, &chat).await?;
        ensure!((rule.next_at > 0) == waits, "A's rule is {rule:?}");
        Ok(())
    })
}
