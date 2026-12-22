//! Stories, profile photos and posts (`scenarios/stories.feature`,
//! `scenarios/profile-photos.feature`) through the `stories`,
//! `profilePhotos` and `posts` capabilities.
//!
//! B cannot post a story or a post through the trait: on a real network
//! "B has a story" and "B has posts" check that B has some, and say to put
//! one up on B's account by hand when not. Stories are watched unseen: the
//! trait has no way for B to list who saw its stories, so "B is not told"
//! checks what B can see here, that nothing from A reached B. The mock's
//! UI half checks the story's viewers themselves.

use anyhow::{anyhow, ensure, Context as _, Result};
use crm_chat_core::{ChatKind, Message, Post};

use super::Args;
use crate::sentence::ChatRef;
use crate::world::World;
use crate::{check, eventually};

/// What the steps found.
#[derive(Debug, Default)]
pub struct Seen {
    pub photos: Option<Vec<Message>>,
    pub posts: Option<Vec<Post>>,
    /// The photo A added (`own_photos.rs`).
    pub new_photo: Option<super::own_photos::NewPhoto>,
    /// The bios and descriptions as they were (`bio.rs`).
    pub bios: super::bio::Bios,
}

/// B's user on A's network: the network's answer for the chat with B, else
/// the one A's stories row has by B's name.
async fn b_user(w: &World) -> Result<String> {
    let direct = w.a_chat(&ChatRef::Direct).await?;
    if let Some(people) = w.a.people() {
        if let Some(person) = people.person_of_chat(&w.aid, &direct).await? {
            return Ok(person.user);
        }
    }
    let stories =
        w.a.story_feed()
            .ok_or_else(|| anyhow!("the network has no stories nor people"))?;
    let authors = stories.story_authors(&w.aid).await?;
    authors
        .into_iter()
        .find(|author| {
            author.person.chat_id.as_deref() == Some(direct.as_str())
                || author.person.name == w.b_name()
        })
        .map(|author| author.person.user)
        .ok_or_else(|| anyhow!("A's network does not say who {} is", w.b_name()))
}

pub async fn b_has_story(w: &mut World, a: Args) -> Result<()> {
    among_authors(w, a)
        .await
        .context("B has no story A sees: put one up on B's account by hand (a photo, for a day)")
}

pub async fn among_authors(w: &mut World, a: Args) -> Result<()> {
    let stories =
        w.a.story_feed()
            .ok_or_else(|| anyhow!("the network has no stories"))?;
    let direct = w.a_chat(&ChatRef::Direct).await.ok();
    eventually!(a.bound(), {
        let authors = stories.story_authors(&w.aid).await?;
        ensure!(
            authors.iter().any(|author| {
                author.count != 0
                    && (author.person.name == w.b_name()
                        || author.person.chat_id.is_some() && author.person.chat_id == direct)
            }),
            "{} is not among {:?}",
            w.b_name(),
            authors.iter().map(|a| &a.person.name).collect::<Vec<_>>()
        );
        Ok(())
    })
}

/// Loads B's stories and each one's file, as the viewer does.
pub async fn watches(w: &mut World, _: Args) -> Result<()> {
    let stories =
        w.a.story_feed()
            .ok_or_else(|| anyhow!("the network has no stories"))?;
    let user = b_user(w).await?;
    let list = stories.stories(&w.aid, &user).await?;
    ensure!(!list.is_empty(), "B has no stories now");
    for story in &list {
        if let Some(media) = &story.message.media {
            w.a.file(&w.aid, media.file_id).await?;
        }
    }
    Ok(())
}

/// Nothing of A's reached B: no message in their chat since the scenario
/// began. (The trait has no list of a story's viewers.)
pub async fn b_not_told(w: &mut World, a: Args) -> Result<()> {
    let started = w.started;
    check!(true, a.bound(), {
        let messages = w.b_messages(&ChatRef::Direct).await?;
        let told = messages
            .iter()
            .filter(|m| !m.outgoing && m.date >= started)
            .map(|m| m.text.clone())
            .collect::<Vec<_>>();
        ensure!(told.is_empty(), "B got {told:?} from A");
        Ok(())
    })
}

pub async fn replies(w: &mut World, a: Args) -> Result<()> {
    let text = a.text(0).to_owned();
    let stories =
        w.a.story_feed()
            .ok_or_else(|| anyhow!("the network has no stories"))?;
    let user = b_user(w).await?;
    let list = stories.stories(&w.aid, &user).await?;
    let story = list
        .iter()
        .find(|story| story.can_reply)
        .ok_or_else(|| anyhow!("B has no story A may answer"))?;
    stories
        .reply_to_story(&w.aid, &user, &story.message.id, &w.expand(&w.tag(&text)))
        .await?;
    w.sent_in.insert(crate::text::plain(&text), ChatRef::Direct);
    w.sent_in.insert(text, ChatRef::Direct);
    Ok(())
}

pub async fn opens_photos(w: &mut World, a: Args) -> Result<()> {
    let photos =
        w.a.photos_of()
            .ok_or_else(|| anyhow!("the network has no profile photos"))?;
    let chat = a.chat(0)?;
    let id = w.a_chat(&chat).await?;
    let dialog = w
        .previews()
        .await?
        .into_iter()
        .find(|row| row.id == id)
        .is_some_and(|row| row.kind == ChatKind::Dialog);
    let page = match dialog {
        true => {
            photos
                .profile_photos(&w.aid, &b_user(w).await?, None)
                .await?
        }
        false => photos.chat_photos(&w.aid, &id, None).await?,
    };
    for photo in &page.photos {
        if let Some(media) = &photo.media {
            w.a.file(&w.aid, media.file_id).await?;
        }
    }
    w.seen.photos = Some(page.photos);
    Ok(())
}

pub async fn sees_photos(w: &mut World, _: Args) -> Result<()> {
    let photos = w
        .seen
        .photos
        .as_ref()
        .ok_or_else(|| anyhow!("A opened no profile photos"))?;
    ensure!(!photos.is_empty(), "B has no profile photo");
    ensure!(
        photos.iter().all(|photo| photo.media.is_some()),
        "a profile photo has no file"
    );
    Ok(())
}

async fn b_posts(w: &World) -> Result<Vec<Post>> {
    let posts =
        w.a.posts_of()
            .ok_or_else(|| anyhow!("the network has no posts"))?;
    let user = b_user(w).await?;
    Ok(posts.posts(&w.aid, &user, None).await?.posts)
}

pub async fn b_has_posts(w: &mut World, _: Args) -> Result<()> {
    let posts = b_posts(w).await?;
    ensure!(
        !posts.is_empty(),
        "B has no posts A sees: put one up on B's account by hand"
    );
    Ok(())
}

pub async fn opens_posts(w: &mut World, _: Args) -> Result<()> {
    let posts = b_posts(w).await?;
    if let Some(post) = posts.first() {
        for message in &post.messages {
            if let Some(media) = &message.media {
                w.a.file(&w.aid, media.thumb_file_id.unwrap_or(media.file_id))
                    .await?;
            }
        }
    }
    w.seen.posts = Some(posts);
    Ok(())
}

pub async fn sees_posts(w: &mut World, _: Args) -> Result<()> {
    let posts = w
        .seen
        .posts
        .as_ref()
        .ok_or_else(|| anyhow!("A opened no posts"))?;
    ensure!(!posts.is_empty(), "B has no posts");
    ensure!(
        posts.iter().all(|post| post
            .messages
            .iter()
            .any(|m| m.media.is_some() || !m.text.is_empty())),
        "a post shows nothing"
    );
    Ok(())
}

/// The newest post's link, sent as a text: what the page's "Send to chat"
/// does.
pub async fn sends_post(w: &mut World, a: Args) -> Result<()> {
    let chat = a.chat(0)?;
    let posts = b_posts(w).await?;
    let link = posts
        .iter()
        .map(|post| post.link.clone())
        .find(|link| !link.is_empty())
        .ok_or_else(|| anyhow!("B's posts have no link"))?;
    let id = w.a_chat(&chat).await?;
    w.a.send_message(&w.aid, &id, &link, None, &Default::default())
        .await?;
    w.seen.posts = Some(posts);
    Ok(())
}

pub async fn b_receives_post(w: &mut World, a: Args) -> Result<()> {
    let chat = a.chat(0)?;
    let link = w
        .seen
        .posts
        .as_ref()
        .and_then(|posts| posts.iter().map(|p| p.link.clone()).find(|l| !l.is_empty()))
        .ok_or_else(|| anyhow!("A sent no post"))?;
    eventually!(a.bound(), {
        let messages = w.b_messages(&chat).await?;
        ensure!(
            messages
                .iter()
                .any(|m| !m.outgoing && m.text.contains(&link)),
            "B has no {link:?} in {chat}"
        );
        Ok(())
    })
}
