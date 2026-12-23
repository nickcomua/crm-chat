//! A's own stories (`scenarios/own-stories.feature`) through the
//! `postStories` capability, seen from B's account through `stories`. Each is
//! for B alone: a test never writes to an account's whole address book.

use anyhow::{anyhow, ensure, Context as _, Result};
use crm_chat_core::{NewStory, Story, Upload};

use super::a::upload;
use super::Args;
use crate::eventually;
use crate::sentence::Kind;
use crate::world::World;

/// Puts a story up that only B may see.
async fn put_up(w: &World, text: &str, upload: Option<Upload>) -> Result<()> {
    let own =
        w.a.own_stories()
            .ok_or_else(|| anyhow!("the network has no postStories"))?;
    let audience = own.story_audience(&w.aid).await?;
    let picked = audience
        .choices
        .iter()
        .find(|choice| choice.picks)
        .ok_or_else(|| anyhow!("no choice takes picked people"))?;
    let story = NewStory {
        text: w.tag(text),
        upload,
        audience: picked.id.clone(),
        people: vec![super::stories::b_user(w).await?],
    };
    let made = own.post_story(&w.aid, story).await?;
    ensure!(
        made.message.outgoing && made.can_delete,
        "the story is not A's own, to take down"
    );
    Ok(())
}

pub async fn puts_up(w: &mut World, a: Args) -> Result<()> {
    put_up(w, a.text(0), None).await
}

pub async fn puts_up_photo(w: &mut World, a: Args) -> Result<()> {
    let file = upload(
        w.a.as_ref(),
        &w.aid,
        Kind::Photo,
        "photo.jpg".into(),
        super::own_photos::PROFILE,
        String::new(),
        0,
    )
    .await?;
    put_up(w, a.text(0), Some(file)).await
}

/// A's story of those words among `stories`.
fn find<'s>(w: &World, stories: &'s [Story], text: &str) -> Option<&'s Story> {
    stories.iter().find(|story| w.is(&story.message.text, text))
}

pub async fn takes_down(w: &mut World, a: Args) -> Result<()> {
    let feed =
        w.a.story_feed()
            .ok_or_else(|| anyhow!("the network has no stories"))?;
    let own =
        w.a.own_stories()
            .ok_or_else(|| anyhow!("the network has no postStories"))?;
    let me = feed
        .story_authors(&w.aid)
        .await?
        .into_iter()
        .find(|author| author.person.relation == crm_chat_core::Relation::Me)
        .context("A's own stories are not among the stories")?;
    let stories = feed.stories(&w.aid, &me.person.user).await?;
    let id = find(w, &stories, a.text(0))
        .map(|story| story.message.id.clone())
        .ok_or_else(|| anyhow!("A has no story {:?}", a.text(0)))?;
    own.delete_story(&w.aid, &id).await?;
    let left = feed.stories(&w.aid, &me.person.user).await?;
    ensure!(find(w, &left, a.text(0)).is_none(), "A still has the story");
    Ok(())
}

async fn b_has(w: &World, text: &str) -> Result<bool> {
    let feed = w
        .b_other
        .network
        .story_feed()
        .ok_or_else(|| anyhow!("B's network has no stories"))?;
    let user = super::own_photos::a_user(w).await?;
    let stories = feed.stories(&w.b_other.id, &user).await?;
    Ok(find(w, &stories, text).is_some())
}

pub async fn b_sees(w: &mut World, a: Args) -> Result<()> {
    eventually!(a.bound(), {
        ensure!(b_has(w, a.text(0)).await?, "B does not see A's story");
        Ok(())
    })
}

pub async fn b_does_not_see(w: &mut World, a: Args) -> Result<()> {
    eventually!(a.bound(), {
        ensure!(!b_has(w, a.text(0)).await?, "B still sees A's story");
        Ok(())
    })
}
