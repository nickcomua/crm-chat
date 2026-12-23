//! A chat's theme on the network, and what the other side reads of a note
//! (`scenarios/live-only/looks.feature`).

use anyhow::{anyhow, bail, ensure, Result};
use crm_chat_network::ChatThemes;

use super::Args;
use crate::eventually;
use crate::sentence::ChatRef;
use crate::world::World;

fn themes(w: &World) -> Result<&dyn ChatThemes> {
    w.a.chat_looks()
        .ok_or_else(|| anyhow!("the network keeps no theme with a chat"))
}

/// Asked for before a theme is tried too: a network that does not offer the
/// usual look refuses here, while the chat still has it.
pub async fn usual(w: &mut World, a: Args) -> Result<()> {
    let chat = w.a_chat(&a.chat(0)?).await?;
    themes(w)?.set_chat_theme(&w.aid, &chat, None).await?;
    Ok(())
}

pub async fn first_theme(w: &mut World, a: Args) -> Result<()> {
    let chat = w.a_chat(&a.chat(0)?).await?;
    let all = themes(w)?.chat_themes(&w.aid).await?;
    println!("  {} themes to choose from", all.len());
    let first = all
        .first()
        .ok_or_else(|| anyhow!("the network has no themes"))?;
    themes(w)?
        .set_chat_theme(&w.aid, &chat, Some(&first.id))
        .await?;
    Ok(())
}

pub async fn has_theme(w: &mut World, a: Args, first: bool) -> Result<()> {
    let chat = w.a_chat(&a.chat(0)?).await?;
    let all = themes(w)?.chat_themes(&w.aid).await?;
    eventually!(a.bound(), {
        let theirs = themes(w)?.chat_theme(&w.aid, &chat).await?;
        match (&theirs, first) {
            (None, false) => {}
            (Some(theme), true) => {
                ensure!(
                    all.first().is_some_and(|known| known.id == *theme),
                    "the chat has another theme"
                );
            }
            (None, true) => bail!("the chat has the usual look"),
            (Some(_), false) => bail!("the chat still has a theme"),
        }
        Ok(())
    })
}

/// What B's app shows under A's name: A's note.
pub async fn b_reads_note(w: &mut World, a: Args) -> Result<()> {
    let chat = w.b_chat(&ChatRef::Direct).await?;
    let other = &w.b_other;
    let status = other
        .network
        .online_status()
        .ok_or_else(|| anyhow!("B's network has no status"))?;
    eventually!(a.bound(), {
        let text = status.status_text(&other.id, &chat).await?;
        ensure!(text == a.text(0), "B reads {text:?}");
        Ok(())
    })
}

/// B writes `text` without the run's mark behind it, which a translator may
/// take for another language, and A translates it.
pub async fn translates_plain(w: &mut World, a: Args) -> Result<()> {
    let text = a.text(0);
    let direct = w.b_conversation(&ChatRef::Direct)?;
    w.b.send_text(&direct, text).await?;
    let chat = w.a_chat(&ChatRef::Direct).await?;
    let id = eventually!(a.bound(), {
        let history = w.history(&chat).await?;
        let theirs = history.iter().rev().find(|m| !m.outgoing && m.text == text);
        theirs
            .map(|m| m.id.clone())
            .ok_or_else(|| anyhow!("B's words did not come"))
    })?;
    let translate =
        w.a.translation()
            .ok_or_else(|| anyhow!("the network has no translate"))?;
    let translation = translate.translate(&w.aid, &chat, &id, "en").await?;
    w.translation = Some(translation.text);
    Ok(())
}
