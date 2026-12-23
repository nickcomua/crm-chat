//! One message with several files, and one of them taken away
//! (`scenarios/live-only/files.feature`).

use anyhow::{anyhow, ensure, Result};
use crm_chat_core::Message;

use super::a::upload;
use super::Args;
use crate::eventually;
use crate::sentence::{ChatRef, Kind};
use crate::world::World;

pub async fn sends(w: &mut World, a: Args) -> Result<()> {
    let caption = a.text(3).to_owned();
    let to = a.chat(4)?;
    let chat = w.a_chat(&to).await?;
    let mut files = Vec::new();
    for at in 0..3 {
        let kind = a.kind(at)?;
        let (name, bytes) = w.sample(kind, None);
        let words = if at == 0 {
            w.tag(&caption)
        } else {
            String::new()
        };
        files.push(upload(w.a.as_ref(), &w.aid, kind, name, &bytes, words, 0).await?);
    }
    w.a.albums()
        .ok_or_else(|| anyhow!("the network sends no albums"))?
        .send_album(&w.aid, &chat, files)
        .await?;
    w.sent_in.insert(caption, to);
    Ok(())
}

/// The files of A's message with the words `text`, in their order: the one
/// that has the words, and those of the same album.
fn files_of<'a>(w: &World, messages: &'a [Message], text: &str) -> Result<Vec<&'a Message>> {
    let first = messages
        .iter()
        .rev()
        .find(|m| !m.deleted && w.is(&m.text, text))
        .ok_or_else(|| anyhow!("no message {text:?}"))?;
    Ok(messages
        .iter()
        .filter(|m| {
            !m.deleted && (m.id == first.id || (m.album.is_some() && m.album == first.album))
        })
        .collect())
}

/// Both sides have the first `count` kinds of the sentence, and no other file.
pub async fn both_have(w: &mut World, a: Args, count: usize) -> Result<()> {
    let kinds = (0..count)
        .map(|at| a.kind(at))
        .collect::<Result<Vec<Kind>>>()?;
    let text = a.text(count);
    let chat = w.a_chat(&ChatRef::Direct).await?;
    eventually!(a.bound(), {
        let sides = [
            ("A", w.history(&chat).await?),
            ("B", w.b_messages(&ChatRef::Direct).await?),
        ];
        for (side, messages) in &sides {
            let files = files_of(w, messages, text)?;
            ensure!(
                files.len() == kinds.len()
                    && files
                        .iter()
                        .zip(&kinds)
                        .all(|(m, kind)| w.is_kind(m, *kind)),
                "{side} has {:?} of {text:?}",
                files
                    .iter()
                    .map(|m| m.media.as_ref().map(|media| media.kind))
                    .collect::<Vec<_>>()
            );
        }
        Ok(())
    })
}
