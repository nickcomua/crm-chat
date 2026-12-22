//! Bios and descriptions (`scenarios/bio.feature`): A's own through the
//! `ownBio` capability, checked from B's side as B's `people` shows A, B's
//! in A's `people` or `profile`, and a group's through `profile`.
//!
//! What was there first is noted before the first change and put back by the
//! scenario's last step. When a step before it fails, the run puts it back
//! at its end ([`crate::hands::take_down`]).

use anyhow::{anyhow, ensure, Context as _, Result};
use crm_chat_network::{Network, OwnBio};

use super::Args;
use crate::eventually;
use crate::sentence::ChatRef;
use crate::world::World;

/// What the steps noted.
#[derive(Debug, Default)]
pub struct Bios {
    /// What A's, B's and the group's said before.
    a_before: Option<String>,
    b_before: Option<String>,
    group_before: Option<String>,
    /// What the network said to one that is too long.
    refused: Option<String>,
}

fn own(network: &dyn Network) -> Result<&dyn OwnBio> {
    network
        .bio()
        .ok_or_else(|| anyhow!("the network has no ownBio"))
}

/// What a chat's profile says, as A sees it: the chat's own words, else the
/// person's, as the page takes them.
async fn profile_says(w: &World, chat: &ChatRef) -> Result<String> {
    let id = w.a_chat(chat).await?;
    if let Some(profiles) = w.a.profiles() {
        let bio = profiles.chat_profile(&w.aid, &id).await?.bio;
        if !bio.is_empty() {
            return Ok(bio);
        }
    }
    let Some(people) = w.a.people() else {
        return Ok(String::new());
    };
    Ok(people
        .person_of_chat(&w.aid, &id)
        .await?
        .map(|person| person.bio)
        .unwrap_or_default())
}

/// A's bio as B sees it.
async fn b_sees_of_a(w: &World) -> Result<String> {
    let other = &w.b_other;
    let direct = w.b_chat(&ChatRef::Direct).await?;
    Ok(other
        .network
        .people()
        .ok_or_else(|| anyhow!("B's network has no people"))?
        .person_of_chat(&other.id, &direct)
        .await?
        .ok_or_else(|| anyhow!("B's network does not say who A is"))?
        .bio)
}

/// Sets A's bio, noting the one before the scenario's first change.
async fn change(w: &mut World, text: &str) -> Result<()> {
    if w.seen.bios.a_before.is_none() {
        let before = own(w.a.as_ref())?.own_bio(&w.aid).await?.text;
        let mut up = w.run.up.lock().await;
        up.a_bio.get_or_insert_with(|| before.clone());
        drop(up);
        w.seen.bios.a_before = Some(before);
    }
    let now = own(w.a.as_ref())?.set_own_bio(&w.aid, text).await?;
    ensure!(
        now.text == text,
        "A set {text:?} and the network answered {:?}",
        now.text
    );
    Ok(())
}

pub async fn a_changes(w: &mut World, a: Args) -> Result<()> {
    change(w, a.text(0)).await
}

pub async fn a_removes(w: &mut World, _: Args) -> Result<()> {
    change(w, "").await
}

pub async fn a_tries_too_long(w: &mut World, _: Args) -> Result<()> {
    let bio = own(w.a.as_ref())?;
    let limit = bio
        .own_bio(&w.aid)
        .await?
        .rule
        .limit
        .context("the network names no limit, so no bio is too long")?;
    let long = "a".repeat(limit as usize + 1);
    let answer = bio.set_own_bio(&w.aid, &long).await;
    let error = answer
        .err()
        .ok_or_else(|| anyhow!("the network took {} characters", limit + 1))?;
    w.seen.bios.refused = Some(error.to_string());
    Ok(())
}

pub async fn a_told_too_long(w: &mut World, _: Args) -> Result<()> {
    let error = w
        .seen
        .bios
        .refused
        .as_deref()
        .context("A tried no bio that is too long")?;
    ensure!(error.contains("too long"), "A is told only {error:?}");
    Ok(())
}

pub async fn a_still_has(w: &mut World, a: Args) -> Result<()> {
    let now = own(w.a.as_ref())?.own_bio(&w.aid).await?.text;
    ensure!(now == a.text(0), "A's bio is {now:?}");
    Ok(())
}

pub async fn a_puts_back(w: &mut World, _: Args) -> Result<()> {
    let before = w
        .seen
        .bios
        .a_before
        .take()
        .context("A's bio was not changed")?;
    own(w.a.as_ref())?.set_own_bio(&w.aid, &before).await?;
    Ok(())
}

pub async fn b_has(w: &mut World, a: Args) -> Result<()> {
    let id = w.b_other.id.clone();
    let network = w.b_other.network.clone();
    let bio = own(network.as_ref())?;
    let before = bio.own_bio(&id).await?.text;
    let mut up = w.run.up.lock().await;
    up.b_bio.get_or_insert_with(|| before.clone());
    drop(up);
    bio.set_own_bio(&id, a.text(0)).await?;
    w.seen.bios.b_before.get_or_insert(before);
    Ok(())
}

pub async fn b_puts_back(w: &mut World, _: Args) -> Result<()> {
    let before = w
        .seen
        .bios
        .b_before
        .take()
        .context("B's bio was not changed")?;
    own(w.b_other.network.as_ref())?
        .set_own_bio(&w.b_other.id, &before)
        .await?;
    Ok(())
}

pub async fn b_sees(w: &mut World, a: Args) -> Result<()> {
    eventually!(a.bound(), {
        let now = b_sees_of_a(w).await?;
        ensure!(now == a.text(0), "B sees A's bio as {now:?}");
        Ok(())
    })
}

pub async fn b_sees_none(w: &mut World, a: Args) -> Result<()> {
    eventually!(a.bound(), {
        let now = b_sees_of_a(w).await?;
        ensure!(now.is_empty(), "B still sees A's bio {now:?}");
        Ok(())
    })
}

pub async fn profile_has(w: &mut World, a: Args) -> Result<()> {
    let chat = a.chat(0)?;
    eventually!(a.bound(), {
        let now = profile_says(w, &chat).await?;
        ensure!(now == a.text(1), "the profile says {now:?}");
        Ok(())
    })
}

async fn describe(w: &World, chat: &ChatRef, text: &str) -> Result<()> {
    let id = w.a_chat(chat).await?;
    w.a.profiles()
        .ok_or_else(|| anyhow!("the network has no profile"))?
        .set_description(&w.aid, &id, text)
        .await
        .context("A changes the group's description (A needs the right to)")?;
    Ok(())
}

pub async fn described(w: &mut World, a: Args) -> Result<()> {
    let chat = a.chat(0)?;
    let before = profile_says(w, &chat).await?;
    let id = w.a_chat(&chat).await?;
    w.run.up.lock().await.described = Some((id, before.clone()));
    describe(w, &chat, a.text(1)).await?;
    w.seen.bios.group_before.get_or_insert(before);
    Ok(())
}

pub async fn description_put_back(w: &mut World, a: Args) -> Result<()> {
    let chat = a.chat(0)?;
    let before = w
        .seen
        .bios
        .group_before
        .take()
        .context("the group's description was not changed")?;
    describe(w, &chat, &before).await?;
    w.run.up.lock().await.described = None;
    Ok(())
}
