//! What the open chat asks for (`scenarios/chat-view.feature`), through the
//! capabilities of `crm_chat_network::chat_view`.

use anyhow::{anyhow, ensure, Result};
use crm_chat_core::{Entity, EntityKind, Quote, SendOptions, UnseenKind};
use crm_chat_network::{markup, QuickReaction, Unseen};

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

/// Nothing is sent while a name is typed: what is offered is asked next.
pub async fn starts_naming(w: &mut World, a: Args) -> Result<()> {
    w.a_chat(&a.chat(0)?).await?;
    Ok(())
}

pub async fn offers_name(w: &mut World, a: Args) -> Result<()> {
    let chat = w.a_chat(&a.chat(0)?).await?;
    let b = w.b_name().to_owned();
    let query: String = b.chars().take(2).collect();
    eventually!(a.bound(), {
        let people =
            w.a.name_people()
                .ok_or_else(|| anyhow!("the network suggests nobody"))?
                .mentionable(&w.aid, &chat, &query)
                .await?;
        ensure!(
            people
                .iter()
                .any(|one| one.name == b && !one.insert.is_empty()),
            "B is not among the {} offered",
            people.len()
        );
        Ok(())
    })
}

/// What the page's Bold does: the network's marks around the word.
pub async fn sends_bold(w: &mut World, a: Args) -> Result<()> {
    let (text, chat, word) = (a.text(0).to_owned(), a.chat(1)?, a.text(2));
    let at = text
        .find(word)
        .ok_or_else(|| anyhow!("{word:?} is not in the text"))?;
    let units = |part: &str| i32::try_from(part.encode_utf16().count()).unwrap_or(i32::MAX);
    let bold = Entity {
        offset: units(&text[..at]),
        length: units(word),
        kind: EntityKind::Bold,
    };
    let marked = markup::write(&text, &[bold], w.a.markup());
    super::a::send_text(w, &chat, &marked, None, &SendOptions::default()).await?;
    Ok(())
}

/// A quote of a part of a message, and the answer to it.
pub async fn answers_part(w: &mut World, a: Args) -> Result<()> {
    let (part, message) = (a.text(0).to_owned(), a.msg(1)?);
    let (_, found) = w.find_arrived(&message).await?;
    let at = found
        .text
        .find(&part)
        .ok_or_else(|| anyhow!("{part:?} is not in {:?}", found.text))?;
    let before = found.text[..at].encode_utf16().count();
    let options = SendOptions {
        quote: Some(Quote {
            text: part,
            position: i32::try_from(before).unwrap_or(i32::MAX),
        }),
        ..SendOptions::default()
    };
    let chat = w.chat_of(&message);
    super::a::send_text(w, &chat, a.text(2), Some(&found.id), &options).await?;
    Ok(())
}

pub async fn quotes_only(w: &mut World, a: Args) -> Result<()> {
    let message = a.msg(0)?;
    eventually!(a.bound(), {
        let (_, found) = w.find(&message).await?;
        let reply = found.reply.ok_or_else(|| anyhow!("it answers nothing"))?;
        ensure!(
            reply.quoted && reply.text == a.text(1),
            "it quotes {:?} (a part: {})",
            reply.text,
            reply.quoted
        );
        Ok(())
    })
}

pub async fn answers_elsewhere(w: &mut World, a: Args) -> Result<()> {
    let message = MsgRef {
        what: Named::Text(a.text(0).to_owned()),
        chat: None,
    };
    let (from, found) = w.find_arrived(&message).await?;
    let options = SendOptions {
        reply_chat: Some(from),
        ..SendOptions::default()
    };
    super::a::send_text(w, &a.chat(1)?, a.text(2), Some(&found.id), &options).await?;
    Ok(())
}
