//! What the open chat asks for (`scenarios/chat-view.feature`), through the
//! capabilities of `crm_chat_network::chat_view`.

use anyhow::{anyhow, ensure, Result};
use crm_chat_core::UnseenKind;
use crm_chat_network::{QuickReaction, Unseen};

use super::Args;
use crate::sentence::{MsgRef, Named};
use crate::world::World;
use crate::{check, eventually};

fn marks(w: &World) -> Result<&dyn Unseen> {
    w.a.unseen_marks()
        .ok_or_else(|| anyhow!("the network keeps no unseen marks"))
}

/// Goes to each unseen one, which sees it (`mark_read` names it).
pub async fn goes_through(w: &mut World, a: Args, kind: UnseenKind) -> Result<()> {
    let chat = a.chat(0)?;
    let message = MsgRef {
        what: Named::Text(a.text(1).to_owned()),
        chat: Some(chat.clone()),
    };
    let id = w.a_chat(&chat).await?;
    eventually!(a.bound(), {
        let (_, last) = w.find(&message).await?;
        let unseen = marks(w)?.unseen(&w.aid, &id, kind).await?;
        ensure!(
            unseen.last() == Some(&last.id),
            "{} unseen in {chat}, and {:?} is not the last",
            unseen.len(),
            a.text(1)
        );
        for one in &unseen {
            w.a.mark_read(&w.aid, &id, std::slice::from_ref(one))
                .await?;
        }
        Ok(())
    })
}

pub async fn none_unseen(w: &mut World, a: Args, kind: UnseenKind) -> Result<()> {
    let chat = a.chat(0)?;
    check!(true, a.bound(), {
        let row = w.row(&chat).await?;
        let unseen = marks(w)?.unseen(&w.aid, &row.id, kind).await?;
        let counted = match kind {
            UnseenKind::Mention => row.mentions,
            UnseenKind::Reaction => row.reactions,
        };
        ensure!(
            unseen.is_empty() && counted == 0,
            "{chat} has {} unseen, and its row says {counted}",
            unseen.len()
        );
        Ok(())
    })
}

pub async fn among_reactors(w: &mut World, a: Args) -> Result<()> {
    let message = a.msg(0)?;
    let emoji = a.text(1).to_owned();
    let b = w.b_name().to_owned();
    eventually!(a.bound(), {
        let (chat, found) = w.find(&message).await?;
        let who =
            w.a.reactors()
                .ok_or_else(|| anyhow!("the network does not say who reacted"))?;
        let page = who
            .who_reacted(&w.aid, &chat, &found.id, None, None)
            .await?;
        ensure!(
            page.people
                .iter()
                .any(|one| (b.is_empty() || one.name == b)
                    && super::checks::same_emoji(&one.emoji, &emoji)),
            "B's {emoji} is not among the {} listed",
            page.people.len()
        );
        Ok(())
    })
}

pub async fn set_quick(w: &mut World, a: Args) -> Result<()> {
    quick(w)?.set_quick_reaction(&w.aid, a.text(0)).await?;
    Ok(())
}

/// What the page's double tap does: the quick reaction, added.
pub async fn double_taps(w: &mut World, a: Args) -> Result<()> {
    let (chat, found) = w.find_arrived(&a.msg(0)?).await?;
    let emoji = quick(w)?.quick_reaction(&w.aid).await?;
    w.a.react(&w.aid, &chat, &found.id, &emoji, true).await?;
    Ok(())
}

fn quick(w: &World) -> Result<&dyn QuickReaction> {
    w.a.quick_react()
        .ok_or_else(|| anyhow!("the network keeps no quick reaction"))
}
