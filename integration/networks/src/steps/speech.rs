//! The network's own speech recogniser (`scenarios/speech.feature`) through
//! the `speechToText` capability. A live account may have no tries left, or
//! none at all: its network's refusal in words is an answer too.

use anyhow::{anyhow, ensure, Context as _, Result};
use crm_chat_network::SpeechToText;

use super::Args;
use crate::world::World;

fn reads(w: &World) -> Result<&dyn SpeechToText> {
    w.a.speech()
        .ok_or_else(|| anyhow!("the network has no speechToText"))
}

pub async fn allowance(w: &mut World, _: Args) -> Result<()> {
    let left = reads(w)?.speech_allowance(&w.aid).await?;
    println!("  the network still reads for A: {left:?}");
    Ok(())
}

pub async fn asks(w: &mut World, a: Args) -> Result<()> {
    let (chat, message) = w.find_arrived(&a.msg(0)?).await?;
    let answer = reads(w)?.transcribe(&w.aid, &chat, &message.id).await;
    w.seen.read_by_network = Some(answer.map_err(|error| error.to_string()));
    Ok(())
}

pub async fn answered(w: &mut World, _: Args) -> Result<()> {
    let answer = w
        .seen
        .read_by_network
        .take()
        .context("A asked the network for no text")?;
    match answer {
        Ok(transcript) => ensure!(
            !transcript.on_device,
            "the network's text says it was made on the device"
        ),
        Err(why) => {
            println!("  the network reads nothing: {why}");
            ensure!(!why.trim().is_empty(), "the network gives no reason");
        }
    }
    Ok(())
}
