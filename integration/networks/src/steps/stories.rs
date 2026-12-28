//! Stories, profile photos and posts (`scenarios/stories.feature`,
//! `scenarios/profile-photos.feature`) through the `stories`,
//! `profilePhotos` and `posts` capabilities.
//!
//! B cannot post a story or a post through the trait: "B has a story" and
//! "B has posts" have B's own test hands put one up ([`crate::hands`]), once
//! for the run, and otherwise say to do it by hand. Stories are watched
//! unseen: "B is not told" asks B's account who was told to have seen the
//! story, and checks that nothing from A reached B's chat.

use std::time::Duration;

use anyhow::{anyhow, ensure, Context as _, Result};
use crm_chat_core::{ChatKind, Message, Post, Story, StoryAuthor};

use super::Args;
use crate::sentence::{ChatRef, Kind};
use crate::world::World;
use crate::{check, eventually};

/// How long a story B just put up may take to reach A.
const ON_ITS_WAY: Duration = Duration::from_secs(60);

/// How long after A looked B's network may take to tell B.
const TOLD: Duration = Duration::from_secs(15);

/// How long A waits between two looks where each is a request to the network.
const BETWEEN_LOOKS: Duration = Duration::from_secs(3);

/// What the steps found.
#[derive(Debug, Default)]
pub struct Seen {
    pub photos: Option<Vec<Message>>,
    pub posts: Option<Vec<Post>>,
    /// How many B's account was told had seen its story before A watched.
    pub told: usize,
    /// The emoji A gave B's story.
    pub reaction: Option<String>,
    /// The photo A added (`own_photos.rs`).
    pub new_photo: Option<super::own_photos::NewPhoto>,
    /// What the network answered when A had it read a voice message.
    pub read_by_network: Option<std::result::Result<crm_chat_core::Transcript, String>>,
    /// The bios and descriptions as they were (`bio.rs`).
    pub bios: super::bio::Bios,
}

/// B's user on A's network: the network's answer for the chat with B, else
/// the one A's stories row has by B's name.
pub(super) async fn b_user(w: &World) -> Result<String> {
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

/// Puts B's story up, unless this run did already. It is on B's profile too,
/// so it is B's post as well: an account without Premium may have very few
/// stories up at once.
async fn put_up(w: &World) -> Result<()> {
    let Some(hands) = &w.run.hands else {
        return Ok(());
    };
    let mut up = w.run.up.lock().await;
    if up.story.is_none() {
        up.story = Some(
            hands
                .post_story(&w.b_other.id)
                .await
                .context("B's account did not post")?,
        );
    }
    Ok(())
}

/// After a look that did not find it: a network without test hooks
/// (Instagram) is asked anew by every look, so they are few there.
async fn between_looks(w: &World) {
    if w.run.hands.is_none() {
        tokio::time::sleep(BETWEEN_LOOKS).await;
    }
}

/// A count of 0 is also a network that does not say (Instagram); then the
/// newest one's date does.
fn has_stories(author: &StoryAuthor) -> bool {
    author.count != 0 || author.newest != 0
}

pub async fn b_has_story(w: &mut World, a: Args) -> Result<()> {
    put_up(w).await?;
    let a = Args {
        within: Some(a.bound().max(ON_ITS_WAY)),
        ..a
    };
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
        let there = authors.iter().any(|author| {
            has_stories(author)
                && (author.person.name == w.b_name()
                    || author.person.chat_id.is_some() && author.person.chat_id == direct)
        });
        if !there {
            between_looks(w).await;
        }
        ensure!(
            there,
            "{} is not among {:?}",
            w.b_name(),
            authors.iter().map(|a| &a.person.name).collect::<Vec<_>>()
        );
        Ok(())
    })
}

/// B's stories as A sees them; the one this run put up is among them.
async fn b_stories(w: &World, user: &str) -> Result<Vec<Story>> {
    let stories =
        w.a.story_feed()
            .ok_or_else(|| anyhow!("the network has no stories"))?;
    let mine = w.run.up.lock().await.story.clone();
    eventually!(ON_ITS_WAY, {
        let list = stories.stories(&w.aid, user).await?;
        if list.is_empty() {
            between_looks(w).await;
        }
        ensure!(!list.is_empty(), "B has no stories now");
        if let Some(mine) = &mine {
            ensure!(
                list.iter().any(|story| story.message.id == *mine),
                "the story B put up is not among the {} A sees",
                list.len()
            );
        }
        Ok(list)
    })
}

/// Loads B's stories and each one's file, as the viewer does.
pub async fn watches(w: &mut World, _: Args) -> Result<()> {
    let user = b_user(w).await?;
    let list = b_stories(w, &user).await?;
    let mine = w.run.up.lock().await.story.clone();
    if let (Some(hands), Some(story)) = (&w.run.hands, mine) {
        w.seen.told = hands.seen_by(&w.b_other.id, &story).await?;
    }
    for story in &list {
        if let Some(media) = &story.message.media {
            w.a.file(&w.aid, media.file_id).await?;
        }
    }
    Ok(())
}

/// B's account was told of nobody more who saw its story, and
/// nothing of A's reached B: no message in their chat since the scenario
/// began.
pub async fn b_not_told(w: &mut World, a: Args) -> Result<()> {
    let started = w.started;
    let story = w.run.up.lock().await.story.clone();
    if let (Some(hands), Some(story)) = (&w.run.hands, story) {
        tokio::time::sleep(TOLD).await;
        let seen = hands.seen_by(&w.b_other.id, &story).await?;
        let before = w.seen.told;
        ensure!(
            seen <= before,
            "B was told that {seen} saw its story, {before} before A did"
        );
    }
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
    let list = b_stories(w, &user).await?;
    let mine = w.run.up.lock().await.story.clone();
    let story = list
        .iter()
        .filter(|story| mine.as_ref().is_none_or(|mine| story.message.id == *mine))
        .find(|story| story.can_reply)
        .ok_or_else(|| anyhow!("B has no story A may answer"))?;
    stories
        .reply_to_story(&w.aid, &user, &story.message.id, &w.expand(&w.tag(&text)))
        .await?;
    w.sent_in.insert(crate::text::plain(&text), ChatRef::Direct);
    w.sent_in.insert(text, ChatRef::Direct);
    Ok(())
}

/// An emoji as every side spells it: "❤️" and "❤" are one.
fn plain(emoji: &str) -> String {
    emoji.chars().filter(|c| *c != '\u{fe0f}').collect()
}

/// B's story that A reacts to: the one this run put up, else the newest A
/// may react to; and the emoji A has on it.
async fn b_story(w: &World, user: &str) -> Result<(Story, Option<String>)> {
    let mine = w.run.up.lock().await.story.clone();
    let story = b_stories(w, user)
        .await?
        .into_iter()
        .filter(|story| mine.as_ref().is_none_or(|mine| story.message.id == *mine))
        .rfind(|story| story.can_react)
        .ok_or_else(|| anyhow!("B has no story A may react to"))?;
    let given = story.message.reactions.iter().find(|r| r.chosen);
    let given = given.map(|given| plain(&given.emoji));
    Ok((story, given))
}

async fn give(w: &World, user: &str, story: &Story, emoji: &str) -> Result<()> {
    let stories =
        w.a.story_feed()
            .ok_or_else(|| anyhow!("the network has no stories"))?;
    Ok(stories
        .react_to_story(&w.aid, user, &story.message.id, emoji)
        .await?)
}

/// What the page has A press: the heart as the network spells it, else the
/// first emoji it takes. Where it takes any, the page's own heart.
fn offered(taken: &[String]) -> &str {
    let heart = taken.iter().find(|emoji| plain(emoji) == "❤");
    heart.or(taken.first()).map_or("❤️", String::as_str)
}

pub async fn reacts(w: &mut World, a: Args) -> Result<()> {
    let user = b_user(w).await?;
    let (story, given) = b_story(w, &user).await?;
    // Telegram's story is up for a day, and has what an earlier scenario or
    // run gave it.
    if given.is_some() && w.a.story_feed().is_some_and(|feed| feed.undoes_reactions()) {
        give(w, &user, &story, "").await?;
        b_has_reaction(w, a.bound(), None).await?;
    }
    let emoji = offered(&story.reactions);
    println!("  A reacts with {emoji} ({})", emoji.escape_unicode());
    w.seen.reaction = Some(plain(emoji));
    give(w, &user, &story, emoji).await
}

pub async fn takes_back(w: &mut World, _: Args) -> Result<()> {
    let user = b_user(w).await?;
    let (story, given) = b_story(w, &user).await?;
    ensure!(given.is_some(), "A has no reaction on B's story");
    give(w, &user, &story, "").await
}

pub async fn shows_reaction(w: &mut World, a: Args, shown: bool) -> Result<()> {
    let user = b_user(w).await?;
    let wanted = w.seen.reaction.clone().filter(|_| shown);
    eventually!(a.bound(), {
        let (_, given) = b_story(w, &user).await?;
        if given != wanted {
            between_looks(w).await;
        }
        ensure!(given == wanted, "A sees {given:?} there, not {wanted:?}");
        Ok(())
    })
}

pub async fn b_sees_reaction(w: &mut World, a: Args, seen: bool) -> Result<()> {
    let wanted = w.seen.reaction.clone().filter(|_| seen);
    b_has_reaction(w, a.bound().max(TOLD), wanted).await
}

/// B's account has `wanted` of A's on its story.
async fn b_has_reaction(w: &World, within: Duration, wanted: Option<String>) -> Result<()> {
    let story = w.run.up.lock().await.story.clone();
    if let (Some(hands), Some(story)) = (&w.run.hands, story) {
        return eventually!(within, {
            let found = hands.reaction(&w.b_other.id, &story).await?;
            let found = found.as_deref().map(plain);
            ensure!(found == wanted, "B has {found:?} of A's, not {wanted:?}");
            Ok(())
        });
    }
    // No hooks: the network brings it to the chat as a message (Instagram).
    let wanted = wanted.ok_or_else(|| anyhow!("no hooks say what is on B's story"))?;
    let started = w.started;
    eventually!(within, {
        let messages = w.b_messages(&ChatRef::Direct).await?;
        let new: Vec<_> = messages
            .iter()
            .filter(|m| !m.outgoing && m.date >= started)
            .map(|m| m.text.clone())
            .collect();
        ensure!(
            new.iter().any(|text| plain(text).contains(&wanted)),
            "B has {new:?} from A, no {wanted}"
        );
        Ok(())
    })
}

/// B has a profile photo: one it has, else a made-up one it gets for the
/// rest of the run.
pub async fn b_has_photo(w: &mut World, _: Args) -> Result<()> {
    let photos =
        w.a.photos_of()
            .ok_or_else(|| anyhow!("the network has no profile photos"))?;
    let user = b_user(w).await?;
    let now = photos.profile_photos(&w.aid, &user, None).await?.photos;
    let mut up = w.run.up.lock().await;
    if !now.is_empty() || up.photo.is_some() {
        return Ok(());
    }
    let other = &w.b_other;
    let own = other.network.own_photos().ok_or_else(|| {
        anyhow!("B has no profile photo, and its network sets none: give it one by hand")
    })?;
    let file = super::a::upload(
        other.network.as_ref(),
        &other.id,
        Kind::Photo,
        "photo.jpg".into(),
        super::own_photos::PROFILE,
        String::new(),
        0,
    )
    .await?;
    let page = own.add_own_photo(&other.id, file).await?;
    up.photo = Some(
        page.photos
            .first()
            .map(|photo| photo.id.clone())
            .ok_or_else(|| anyhow!("B added a photo and has none"))?,
    );
    drop(up);
    eventually!(ON_ITS_WAY, {
        let now = photos.profile_photos(&w.aid, &user, None).await?.photos;
        ensure!(!now.is_empty(), "A does not see the photo B added");
        Ok(())
    })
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
    if b_posts(w).await?.is_empty() {
        put_up(w).await?;
    }
    eventually!(ON_ITS_WAY, {
        let posts = b_posts(w).await?;
        ensure!(
            !posts.is_empty(),
            "B has no posts A sees: put one up on B's account by hand"
        );
        Ok(())
    })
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

async fn post_link(w: &World) -> Result<String> {
    b_posts(w)
        .await?
        .into_iter()
        .map(|post| post.link)
        .find(|link| !link.is_empty())
        .ok_or_else(|| anyhow!("B's posts have no link"))
}

/// The newest post's link, sent as a text: what the page's "Send to chat"
/// does.
pub async fn sends_post(w: &mut World, a: Args) -> Result<()> {
    let chat = a.chat(0)?;
    let mut link = post_link(w).await;
    if link.is_err() {
        // Telegram links to a post by its author's public name, which a
        // test account may not have: it gets one, once and for good.
        if let Some(profiles) = w.b_other.network.profiles() {
            let name = format!("crmchat_b_{}", crate::text::Nonce::run());
            profiles.set_username(&w.b_other.id, &name).await?;
            link = eventually!(ON_ITS_WAY, { post_link(w).await });
        }
    }
    let link = link?;
    let id = w.a_chat(&chat).await?;
    w.a.send_message(&w.aid, &id, &link, None, &Default::default())
        .await?;
    w.seen.posts = Some(b_posts(w).await?);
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

#[cfg(test)]
mod tests {
    use crm_chat_core::{Person, StoryAuthor};

    #[test]
    fn a_network_that_does_not_count_stories_still_has_them() {
        let author = |count, newest| StoryAuthor {
            person: Person::default(),
            count,
            newest,
            until: 0,
            seen: 0,
        };
        assert!(super::has_stories(&author(0, 1_798_000_000)));
        assert!(super::has_stories(&author(2, 1_798_000_000)));
        assert!(!super::has_stories(&author(0, 0)));
    }

    #[test]
    fn a_reacts_with_the_heart_as_the_network_spells_it() {
        let offered = |taken: &[&str]| {
            let taken: Vec<_> = taken.iter().map(|&emoji| emoji.to_owned()).collect();
            super::offered(&taken).to_owned()
        };
        assert_eq!(offered(&["👍", "\u{2764}"]), "\u{2764}");
        assert_eq!(offered(&["💚"]), "💚");
        assert_eq!(offered(&[]), "\u{2764}\u{fe0f}");
    }
}
