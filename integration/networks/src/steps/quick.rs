//! Words kept to be sent again (`scenarios/quick-replies.feature`).

use anyhow::{anyhow, ensure, Result};
use crm_chat_core::{QuickReply, SendOptions};
use crm_chat_network::QuickReplies;

use super::a::send_text;
use super::Args;
use crate::world::World;

fn replies(w: &World) -> Result<&dyn QuickReplies> {
    w.a.keeps_replies()
        .ok_or_else(|| anyhow!("the network keeps no quick replies"))
}

async fn find(w: &World, shortcut: &str) -> Result<Option<QuickReply>> {
    let known = replies(w)?.quick_replies(&w.aid).await?;
    Ok(known.into_iter().find(|one| one.shortcut == shortcut))
}

async fn known(w: &World, shortcut: &str) -> Result<QuickReply> {
    find(w, shortcut)
        .await?
        .ok_or_else(|| anyhow!("A has no quick reply {shortcut:?}"))
}

pub async fn keeps(w: &mut World, a: Args) -> Result<()> {
    let id = find(w, a.text(0)).await?.map(|one| one.id);
    let reply = QuickReply {
        id: id.unwrap_or_default(),
        shortcut: a.text(0).into(),
        text: a.text(1).into(),
    };
    replies(w)?.save_quick_reply(&w.aid, &reply).await?;
    Ok(())
}

pub async fn has_it(w: &mut World, a: Args) -> Result<()> {
    let reply = known(w, a.text(0)).await?;
    ensure!(reply.text == a.text(1), "it says {:?}", reply.text);
    Ok(())
}

pub async fn has_none(w: &mut World, a: Args) -> Result<()> {
    ensure!(find(w, a.text(0)).await?.is_none(), "it is still there");
    Ok(())
}

pub async fn sends(w: &mut World, a: Args) -> Result<()> {
    let text = known(w, a.text(0)).await?.text;
    send_text(w, &a.chat(1)?, &text, None, &SendOptions::default()).await?;
    Ok(())
}

pub async fn deletes(w: &mut World, a: Args) -> Result<()> {
    let reply = known(w, a.text(0)).await?;
    replies(w)?.delete_quick_reply(&w.aid, &reply.id).await?;
    Ok(())
}
