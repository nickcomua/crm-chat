//! A's own photos and a group's (`scenarios/profile-photos.feature`)
//! through the `ownPhotos` capability, checked from B's side through
//! `profilePhotos`.
//!
//! Each network names a photo its own way for each viewer, so "the new
//! photo" is the one B sees that B did not see before A added it: the step
//! that adds notes what B saw first. Deleting it undoes the addition.

use std::collections::BTreeSet;

use anyhow::{anyhow, ensure, Context as _, Result};
use crm_chat_core::PhotoPage;

use super::a::upload;
use super::Args;
use crate::eventually;
use crate::sentence::{ChatRef, Kind};
use crate::world::World;

/// A made-up square picture, large enough for a profile photo (WhatsApp
/// answers 406 to one of 320 pixels).
pub const PROFILE: &[u8] = include_bytes!("../../samples/profile.jpg");

/// The photo A added: whose (A's own, or a group's) and A's id for it, and
/// the ids B saw before.
#[derive(Debug)]
pub struct NewPhoto {
    chat: Option<ChatRef>,
    id: String,
    before: BTreeSet<String>,
}

/// A's user on B's network, by the chat with A.
pub(super) async fn a_user(w: &World) -> Result<String> {
    let other = &w.b_other;
    let direct = w.b_chat(&ChatRef::Direct).await?;
    let people = other
        .network
        .people()
        .ok_or_else(|| anyhow!("B's network has no people"))?;
    let person = people.person_of_chat(&other.id, &direct).await?;
    Ok(person
        .ok_or_else(|| anyhow!("B's network does not say who A is"))?
        .user)
}

/// The ids of the photos B sees: A's (`chat` none) or the group's.
async fn b_sees(w: &World, chat: Option<&ChatRef>) -> Result<BTreeSet<String>> {
    let other = &w.b_other;
    let photos = other
        .network
        .photos_of()
        .ok_or_else(|| anyhow!("B's network has no profile photos"))?;
    let page = match chat {
        None => {
            photos
                .profile_photos(&other.id, &a_user(w).await?, None)
                .await?
        }
        Some(chat) => {
            let id = w.b_chat(chat).await?;
            photos.chat_photos(&other.id, &id, None).await?
        }
    };
    Ok(page.photos.into_iter().map(|photo| photo.id).collect())
}

async fn adds(w: &mut World, chat: Option<ChatRef>) -> Result<()> {
    let own =
        w.a.own_photos()
            .ok_or_else(|| anyhow!("the network has no ownPhotos"))?;
    let before = b_sees(w, chat.as_ref()).await?;
    let file = upload(
        w.a.as_ref(),
        &w.aid,
        Kind::Photo,
        "photo.jpg".into(),
        PROFILE,
        String::new(),
        0,
    )
    .await?;
    let page: PhotoPage = match &chat {
        None => own.add_own_photo(&w.aid, file).await?,
        Some(chat) => {
            let id = w.a_chat(chat).await?;
            own.add_chat_photo(&w.aid, &id, file).await?
        }
    };
    // The page the network answers with leads with the current photo: the
    // new one.
    let id = page
        .photos
        .first()
        .map(|photo| photo.id.clone())
        .ok_or_else(|| anyhow!("A added a photo and has none"))?;
    if chat.is_none() {
        w.run.up.lock().await.a_photo = Some(id.clone());
    }
    w.seen.new_photo = Some(NewPhoto { chat, id, before });
    Ok(())
}

pub async fn adds_own(w: &mut World, _: Args) -> Result<()> {
    adds(w, None).await
}

pub async fn adds_to_chat(w: &mut World, a: Args) -> Result<()> {
    adds(w, Some(a.chat(0)?)).await
}

fn new_photo<'w>(w: &'w World, chat: Option<&ChatRef>) -> Result<&'w NewPhoto> {
    w.seen
        .new_photo
        .as_ref()
        .filter(|photo| photo.chat.as_ref() == chat)
        .context("A added no such photo")
}

async fn deletes(w: &mut World, chat: Option<ChatRef>) -> Result<()> {
    let own =
        w.a.own_photos()
            .ok_or_else(|| anyhow!("the network has no ownPhotos"))?;
    let photo = new_photo(w, chat.as_ref())?.id.clone();
    let page = match &chat {
        None => {
            let page = own.delete_own_photo(&w.aid, &photo).await?;
            w.run.up.lock().await.a_photo = None;
            page
        }
        Some(chat) => {
            let id = w.a_chat(chat).await?;
            own.delete_chat_photo(&w.aid, &id, &photo).await?
        }
    };
    ensure!(
        page.photos.iter().all(|left| left.id != photo),
        "A still has the photo {photo}"
    );
    Ok(())
}

pub async fn deletes_own(w: &mut World, _: Args) -> Result<()> {
    deletes(w, None).await
}

pub async fn deletes_from_chat(w: &mut World, a: Args) -> Result<()> {
    deletes(w, Some(a.chat(0)?)).await
}

/// B sees a photo it did not see before A added one, or (`gone`) sees none
/// it did not see before.
async fn b_check(w: &mut World, a: Args, chat: Option<ChatRef>, gone: bool) -> Result<()> {
    let before = new_photo(w, chat.as_ref())?.before.clone();
    eventually!(a.bound(), {
        let now = b_sees(w, chat.as_ref()).await?;
        let new = now.difference(&before).collect::<Vec<_>>();
        match gone {
            false => ensure!(!new.is_empty(), "B sees only {now:?}, as before"),
            true => ensure!(new.is_empty(), "B still sees {new:?}"),
        }
        Ok(())
    })
}

pub async fn b_sees_own(w: &mut World, a: Args) -> Result<()> {
    b_check(w, a, None, false).await
}

pub async fn b_no_longer_sees_own(w: &mut World, a: Args) -> Result<()> {
    b_check(w, a, None, true).await
}

pub async fn b_sees_chat(w: &mut World, a: Args) -> Result<()> {
    let chat = a.chat(0)?;
    b_check(w, a, Some(chat), false).await
}

pub async fn b_no_longer_sees_chat(w: &mut World, a: Args) -> Result<()> {
    let chat = a.chat(0)?;
    b_check(w, a, Some(chat), true).await
}
