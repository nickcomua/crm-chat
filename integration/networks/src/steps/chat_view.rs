//! What the open chat asks for (`scenarios/chat-view.feature`), through the
//! capabilities of `crm_chat_network::chat_view`.

use anyhow::{anyhow, ensure, Result};
use crm_chat_core::{Entity, EntityKind, GifItem, MediaKind, Quote, SendOptions, UnseenKind};
use crm_chat_network::{markup, Gifs, QuickReaction, Unseen};

use super::Args;
use crate::sentence::{ChatRef, MsgRef, Named};
use crate::world::World;
use crate::{check, eventually};

fn marks(w: &World) -> Result<&dyn Unseen> {
    w.a.unseen_marks()
        .ok_or_else(|| anyhow!("the network keeps no unseen marks"))
}

/// Goes to each unseen one, which sees it (`mark_read` names it).
pub async fn goes_through(w: &mut World, a: Args, kind: UnseenKind) -> Result<()> {
    let chat = a.chat(0)?;
    let id = w.a_chat(&chat).await?;
    // A message that names A has A's name before the text (`Peer`).
    let named = w.tag(a.text(1));
    eventually!(a.bound(), {
        let history = w.history(&id).await?;
        let last = history
            .iter()
            .rev()
            .find(|m| w.is(&m.text, a.text(1)) || m.text.ends_with(&named))
            .ok_or_else(|| anyhow!("no message {:?} in {chat}", a.text(1)))?;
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
            page.people.iter().any(|one| (b.is_empty() || one.name == b)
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

fn gifs(w: &World) -> Result<&dyn Gifs> {
    w.a.gifs().ok_or_else(|| anyhow!("the network has no GIFs"))
}

/// B's newest GIF is saved, and stands first among the saved ones.
pub async fn saves_gif(w: &mut World, a: Args) -> Result<()> {
    let chat = w.a_chat(&ChatRef::Direct).await?;
    let id = eventually!(a.bound(), {
        w.history(&chat)
            .await?
            .iter()
            .rev()
            .find(|message| {
                !message.outgoing
                    && message
                        .media
                        .as_ref()
                        .is_some_and(|media| media.kind == MediaKind::Animation)
            })
            .map(|message| message.id.clone())
            .ok_or_else(|| anyhow!("no GIF from B yet"))
    })?;
    gifs(w)?.save_gif(&w.aid, &chat, &id).await?;
    Ok(())
}

pub async fn sends_saved_gif(w: &mut World, a: Args) -> Result<()> {
    let first = gifs(w)?.saved_gifs(&w.aid).await?.into_iter().next();
    let gif = first.ok_or_else(|| anyhow!("no GIF is saved"))?;
    send_gif(w, &a.chat(0)?, &gif).await
}

pub async fn sends_found_gif(w: &mut World, a: Args) -> Result<()> {
    let page = gifs(w)?.search_gifs(&w.aid, a.text(0), None).await?;
    let gif = page
        .gifs
        .into_iter()
        .next()
        .ok_or_else(|| anyhow!("no GIF was found"))?;
    send_gif(w, &a.chat(1)?, &gif).await
}

async fn send_gif(w: &mut World, chat: &ChatRef, gif: &GifItem) -> Result<()> {
    let id = w.a_chat(chat).await?;
    gifs(w)?
        .send_gif(&w.aid, &id, gif, None, &SendOptions::default())
        .await?;
    Ok(())
}

/// How much of the video's middle is asked for.
const PIECE: u64 = 64 * 1024;

/// A piece of the file from its middle, before anything asked for the whole.
pub async fn plays_middle(w: &mut World, a: Args) -> Result<()> {
    let message = a.msg(0)?;
    let (file, total, piece) = eventually!(a.bound(), {
        let (_, found) = w.find(&message).await?;
        let media = found.media.ok_or_else(|| anyhow!("it has no file"))?;
        ensure!(media.kind == MediaKind::Video, "it is no video");
        let streaming =
            w.a.streaming()
                .ok_or_else(|| anyhow!("the network gives no pieces of a file"))?;
        let total = streaming
            .file_piece(&w.aid, media.file_id, 0, 1)
            .await?
            .total;
        let middle = streaming
            .file_piece(&w.aid, media.file_id, total / 2, PIECE)
            .await?;
        ensure!(
            !middle.bytes.is_empty(),
            "nothing at {} of {total}",
            total / 2
        );
        Ok((media.file_id, total, middle.bytes))
    })?;
    let path = w.a.file_path(&w.aid, file).await?;
    let whole = tokio::fs::read(&path).await?;
    let from = usize::try_from(total / 2)?;
    ensure!(
        whole.len() as u64 == total,
        "{} of {total} bytes",
        whole.len()
    );
    ensure!(
        whole.get(from..from + piece.len()) == Some(&piece[..]),
        "the piece is not that part of the file"
    );
    Ok(())
}
