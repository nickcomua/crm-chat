//! Bios and descriptions (`scenarios/bio.feature`): A's own through the
//! `ownBio` capability, checked from B's side as B's `people` shows A, B's
//! in A's `people` or `profile`, and a group's through `profile`.
//!
//! What was there first is noted before the first change and put back by the
//! scenario's last step. When a step before it fails, the run puts it back
//! at its end ([`crate::hands::take_down`]).

use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, ensure, Context as _, Result};
use crm_chat_network::{Network, OwnBio};

use super::Args;
use crate::sentence::{ChatRef, Side};
use crate::world::{World, POLL};

/// How long the other side may show an older bio.
const OTHER_SIDE: Duration = Duration::from_secs(90);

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

/// Whose bio is read, and from which side.
enum Seen<'a> {
    AByB,
    ByA(&'a ChatRef),
}

/// Waits until a bio reads as `wanted`. Only a different text is waited out:
/// what the network refuses is not asked again.
async fn comes_to(w: &World, seen: Seen<'_>, wanted: &str, bound: Duration) -> Result<()> {
    let deadline = Instant::now() + bound;
    loop {
        let now = match &seen {
            Seen::AByB => b_sees_of_a(w).await,
            Seen::ByA(chat) => profile_says(w, chat).await,
        };
        let now = match now {
            Ok(now) => now,
            Err(error) => return Err(no_more(w, error).await),
        };
        if now == wanted {
            return Ok(());
        }
        ensure!(Instant::now() < deadline, "it still reads {now:?}");
        tokio::time::sleep(POLL).await;
    }
}

/// After a refusal the run changes no bio any more.
async fn no_more(w: &World, error: anyhow::Error) -> anyhow::Error {
    let mut up = w.run.up.lock().await;
    up.bios_unread.get_or_insert_with(|| format!("{error:#}"));
    error
}

/// A bio as it was before the run changed it. Refuses when it cannot be
/// read for certain, since what is not known cannot be put back: the
/// account and the other side must read the same, and no bio this run wrote
/// may have read back as something else.
async fn known_before(w: &World, side: Side) -> Result<String> {
    if let Some(why) = &w.run.up.lock().await.bios_unread {
        bail!("no bio is changed any more: {why}");
    }
    let (network, id) = match side {
        Side::A => (w.a.as_ref(), &w.aid),
        Side::B => (w.b_other.network.as_ref(), &w.b_other.id),
    };
    let own = match own(network)?.own_bio_now(id).await {
        Ok(bio) => bio.text,
        Err(error) => {
            return Err(no_more(w, error.into()).await)
                .context("the bio cannot be read, so it is not changed")
        }
    };
    let first = {
        let up = w.run.up.lock().await;
        match side {
            Side::A => up.a_bio.is_none(),
            Side::B => up.b_bio.is_none(),
        }
    };
    if first {
        let seen = match side {
            Side::A => Seen::AByB,
            Side::B => Seen::ByA(&ChatRef::Direct),
        };
        // The other side may keep an older copy for a while.
        comes_to(w, seen, &own, OTHER_SIDE).await.with_context(|| {
            format!("{side:?}'s bio is not changed: it reads {own:?} there, and not so from the other side")
        })?;
        println!("  {side:?}'s bio before the run: {own:?}");
    }
    Ok(own)
}

/// Writes a bio and reads it back; when it reads as something else, the run
/// changes no bio again.
async fn write(w: &World, side: Side, text: &str) -> Result<()> {
    let (network, id) = match side {
        Side::A => (w.a.as_ref(), &w.aid),
        Side::B => (w.b_other.network.as_ref(), &w.b_other.id),
    };
    let bio = own(network)?;
    let answer = match bio.set_own_bio(id, text).await {
        Ok(answer) => answer.text,
        Err(error) => return Err(no_more(w, error.into()).await),
    };
    ensure!(
        answer == text,
        "set {text:?}, and the network answered {answer:?}"
    );
    let now = bio.own_bio_now(id).await.map(|bio| bio.text);
    if !matches!(&now, Ok(now) if now == text) {
        let why = format!("{side:?}'s bio was set to {text:?} and reads {now:?}");
        w.run.up.lock().await.bios_unread = Some(why.clone());
        bail!(why);
    }
    Ok(())
}

/// Sets A's bio, noting the one before the scenario's first change.
async fn change(w: &mut World, text: &str) -> Result<()> {
    if w.seen.bios.a_before.is_none() {
        let before = known_before(w, Side::A).await?;
        let mut up = w.run.up.lock().await;
        up.a_bio.get_or_insert_with(|| before.clone());
        drop(up);
        w.seen.bios.a_before = Some(before);
    }
    write(w, Side::A, text).await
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
    let now = own(w.a.as_ref())?.own_bio_now(&w.aid).await?.text;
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
    let before = known_before(w, Side::B).await?;
    let mut up = w.run.up.lock().await;
    up.b_bio.get_or_insert_with(|| before.clone());
    drop(up);
    w.seen.bios.b_before.get_or_insert(before);
    write(w, Side::B, a.text(0)).await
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
    comes_to(w, Seen::AByB, a.text(0), a.bound())
        .await
        .context("A's bio, as B sees it")
}

pub async fn b_sees_none(w: &mut World, a: Args) -> Result<()> {
    comes_to(w, Seen::AByB, "", a.bound())
        .await
        .context("A's bio, as B sees it")
}

pub async fn profile_has(w: &mut World, a: Args) -> Result<()> {
    comes_to(w, Seen::ByA(&a.chat(0)?), a.text(1), a.bound())
        .await
        .context("the chat's profile")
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
