//! Profile photos, stories and posts in the mock (`docs/plans/people.md`).
//!
//! Seeded with the world: B has three profile photos, C and A one, "Test
//! group" two. B has stories (a photo, a video, a text) and C one (a
//! photo), each for a day. B has posts: a photo, an album of three, a
//! video, a text.
//!
//! Stories are always seen unseen: nothing A's side calls tells an author
//! it looked. Each story keeps who was told ([`StoryData::viewers`]); A's
//! calls never add to it, and the peers' `story_views` operation answers it
//! for the tests. A's own stories (`postStories`) are up for the peers who
//! may see them (`stories_of`), and `see_story` has a peer look at one. A story's id (`story:<n>`) is no message id: any message
//! call given one fails loudly (see `world::mid`), as marking it read or
//! played would tell its author.
//!
//! Ids: profile photos `photo:<owner>:<n>`, stories `story:<n>`, posts
//! `post:<n>` (each of its messages `post:<n>:<i>`).

use std::collections::{BTreeMap, BTreeSet};

use async_trait::async_trait;
use crm_chat_core::{
    AudienceChoice, ChatKind, LiveEvent, Media, MediaKind, Message, Network as Net, NewStory,
    Person, PersonAt, PhotoPage, Post, PostPage, Reaction, ReadBy, Relation, Sender, Story,
    StoryAudience, StoryAuthor,
};
use crm_chat_network::{Error, Result};
use crm_chat_network::{OwnStories, Posts, ProfilePhotos, Stories};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::samples;
use crate::world::{A, B, C, ChatData, Content, State, Who, keys, name_of};
use crate::{MockNetwork, MockPeer};

/// How long a story stays.
pub const STORY_SECONDS: i32 = 24 * 60 * 60;

/// The part of the world this module keeps.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Social {
    pub next: u64,
    /// Each owner's profile photos (a user, or `chat:<key>`), newest first.
    pub photos: BTreeMap<String, Vec<PhotoData>>,
    /// The bio of each user who wrote one since the world began (`bio.rs`).
    pub bios: BTreeMap<String, String>,
    /// Oldest first.
    pub stories: Vec<StoryData>,
    /// Oldest first.
    pub posts: Vec<PostData>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PhotoData {
    pub id: String,
    pub date: i32,
    pub media: Option<Media>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct StoryData {
    pub id: String,
    pub author: String,
    pub date: i32,
    pub until: i32,
    pub text: String,
    pub media: Option<Media>,
    /// Who may see it; everyone when none are named.
    pub only: BTreeSet<String>,
    /// Who the author was told saw it. A's calls never add to it.
    pub viewers: BTreeSet<String>,
    /// Each user's emoji on it.
    pub reactions: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PostData {
    pub id: String,
    pub author: String,
    pub date: i32,
    pub text: String,
    pub media: Vec<Media>,
}

fn bad(text: impl Into<String>) -> Error {
    Error::new(text)
}

/// A user id as the page has it: `b` or `user:b`.
fn user_of(user: &str) -> &str {
    user.strip_prefix("user:").unwrap_or(user)
}

fn known(user: &str) -> Result<&'static str> {
    match user_of(user) {
        A => Ok(A),
        B => Ok(B),
        C => Ok(C),
        other => Err(bad(format!("No such user: {other:?}"))),
    }
}

/// What a post or story of a kind carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Photo,
    Video,
    Text,
    Album,
}

impl State {
    fn new_media(&mut self, kind: MediaKind, seed: u8) -> Media {
        let sample = samples::sample(kind);
        let bytes = if kind == MediaKind::Photo {
            samples::png(sample.width as u32, sample.height as u32, seed)
        } else {
            sample.bytes.clone()
        };
        let file = self.store_bytes(&sample.name, &sample.mime, &bytes);
        let mut media = self.media_for(kind, file);
        media.width = sample.width;
        media.height = sample.height;
        media.duration = sample.duration;
        if kind == MediaKind::Video {
            let still = samples::png(sample.width as u32, sample.height as u32, seed);
            media.thumb_file_id = Some(self.store_bytes("thumb.png", "image/png", &still));
        }
        media
    }

    pub(crate) fn social_id(&mut self) -> u64 {
        self.world.social.next += 1;
        self.world.social.next
    }

    /// Adds a profile photo, newest first; answers its id.
    pub fn add_photo(&mut self, owner: &str) -> String {
        let n = self.social_id();
        let media = self.new_media(MediaKind::Photo, (n % 200) as u8 + 20);
        let id = format!("photo:{owner}:{n}");
        let date = self.now();
        self.world
            .social
            .photos
            .entry(owner.to_owned())
            .or_default()
            .insert(
                0,
                PhotoData {
                    id: id.clone(),
                    date,
                    media: Some(media),
                },
            );
        self.photos_changed(owner);
        id
    }

    /// Tells A's sessions that who has stories changed, where the network
    /// tells of it (`storyNews`).
    fn stories_changed(&mut self) {
        if crate::poses::has(self.pose, crm_chat_network::vocabulary::STORY_NEWS) {
            self.tell_a(|_, _| Some(LiveEvent::Stories));
        }
    }

    /// A new story of `author`'s, up for `seconds`; answers its id.
    fn put_up(&mut self, author: &str, making: &Making) -> String {
        let id = self.post_story(author, making.kind, &making.text);
        if let (Some(seconds), Some(story)) = (making.seconds, self.world.social.stories.last_mut())
        {
            story.until = story.date + seconds;
        }
        self.stories_changed();
        id
    }

    /// A new story of `author`'s; answers its id.
    pub fn post_story(&mut self, author: &str, kind: Kind, text: &str) -> String {
        let n = self.social_id();
        let media = match kind {
            Kind::Photo | Kind::Album => Some(self.new_media(MediaKind::Photo, n as u8)),
            Kind::Video => Some(self.new_media(MediaKind::Video, n as u8)),
            Kind::Text => None,
        };
        let date = self.now();
        let id = format!("story:{n}");
        self.world.social.stories.push(StoryData {
            id: id.clone(),
            author: author.to_owned(),
            date,
            until: date + STORY_SECONDS,
            text: text.to_owned(),
            media,
            ..StoryData::default()
        });
        id
    }

    /// A new post of `author`'s; answers its id.
    pub fn add_post(&mut self, author: &str, kind: Kind, text: &str, count: usize) -> String {
        let n = self.social_id();
        let media = match kind {
            Kind::Photo => vec![self.new_media(MediaKind::Photo, n as u8)],
            Kind::Album => (0..count.max(2))
                .map(|i| self.new_media(MediaKind::Photo, (n as u8).wrapping_add(i as u8 * 31)))
                .collect(),
            Kind::Video => vec![self.new_media(MediaKind::Video, n as u8)],
            Kind::Text => Vec::new(),
        };
        let id = format!("post:{n}");
        let date = self.now();
        self.world.social.posts.push(PostData {
            id: id.clone(),
            author: author.to_owned(),
            date,
            text: text.to_owned(),
            media,
        });
        id
    }

    /// The seeded photos, stories and posts (called by `reset`).
    pub fn seed_social(&mut self) {
        // Seeded a little in the past, oldest first, so new ones are newer.
        for owner in [A, C, B, B, B] {
            self.add_photo(owner);
        }
        let group = format!("chat:{}", keys::GROUP);
        self.add_photo(&group);
        self.add_photo(&group);
        self.post_story(B, Kind::Photo, "B's photo story");
        self.post_story(B, Kind::Video, "");
        self.post_story(B, Kind::Text, "B's text story");
        self.post_story(C, Kind::Photo, "C's story");
        self.add_post(B, Kind::Photo, "B's photo post", 1);
        self.add_post(B, Kind::Album, "B's album post", 3);
        self.add_post(B, Kind::Video, "B's video post", 1);
        self.add_post(B, Kind::Text, "B's text post", 0);
        let past = self.now() - 3600;
        let social = &mut self.world.social;
        for (n, story) in social.stories.iter_mut().enumerate() {
            story.date = past + n as i32;
            story.until = story.date + STORY_SECONDS;
        }
        for (n, post) in social.posts.iter_mut().enumerate() {
            post.date = past + n as i32;
        }
    }

    /// The stories of `author` still up, oldest first.
    fn live_stories(&self, author: &str) -> impl Iterator<Item = &StoryData> {
        let now = self.now();
        let author = author.to_owned();
        self.world
            .social
            .stories
            .iter()
            .filter(move |s| s.author == author && s.until > now)
    }

    /// The chat key of A's direct chat with `user`, if A has one.
    fn direct_key(&self, user: &str) -> Option<String> {
        self.world
            .chats
            .values()
            .filter(|c| c.kind == ChatKind::Dialog && c.members.iter().any(|m| m == user))
            .filter(|c| c.members.iter().any(|m| m == A))
            .min_by_key(|c| c.dialog.as_deref() != Some("plain"))
            .map(|c| c.key.clone())
    }

    /// Someone as A's account sees them.
    pub fn person_for(&self, account: &str, user: &str) -> Person {
        let chat_id = self
            .direct_key(user)
            .filter(|key| self.listed(&self.world.chats[key], A))
            .map(|key| State::chat_id(Who::device(account), &key, None));
        Person {
            user: user.to_owned(),
            name: name_of(user).into(),
            username: format!("{user}_mock"),
            photo: self
                .world
                .social
                .photos
                .get(user)
                .and_then(|photos| photos.first())
                .and_then(|p| p.media.as_ref())
                .map(|m| m.file_id),
            link: format!("https://mock.example/{user}"),
            relation: match user {
                A => Relation::Me,
                B => Relation::Friend,
                _ => Relation::None,
            },
            chat_id,
            ..Person::default()
        }
    }

    /// The file of the current photo of a chat, for its row: a group's own,
    /// or the other person's.
    pub(crate) fn photo_on_row(&self, chat: &ChatData, who: Who) -> Option<i32> {
        let owner = match chat.kind {
            ChatKind::Dialog => chat.others(who.user).next()?.to_owned(),
            ChatKind::Saved => who.user.to_owned(),
            _ => format!("chat:{}", chat.key),
        };
        let current = self.world.social.photos.get(&owner)?.first()?;
        current.media.as_ref().map(|media| media.file_id)
    }

    /// Tells A the rows `owner`'s photos are on.
    pub(crate) fn photos_changed(&mut self, owner: &str) {
        let keys: Vec<String> = self
            .world
            .chats
            .iter()
            .filter(|(key, chat)| match chat.kind {
                ChatKind::Dialog => chat.others(A).any(|other| other == owner),
                ChatKind::Saved => owner == A,
                _ => owner.strip_prefix("chat:") == Some(key.as_str()),
            })
            .map(|(key, _)| key.clone())
            .collect();
        for key in keys {
            self.refresh(&key);
        }
    }

    pub(crate) fn photo_page(&self, owner: &str) -> PhotoPage {
        let photos = self
            .world
            .social
            .photos
            .get(owner)
            .map(|photos| {
                photos
                    .iter()
                    .map(|p| social_message(&p.id, owner, p.date, "", p.media.clone(), None))
                    .collect()
            })
            .unwrap_or_default();
        PhotoPage { photos, next: None }
    }

    fn story_of(&self, s: &StoryData, user: &str) -> Story {
        let mut message = social_message(&s.id, &s.author, s.date, &s.text, s.media.clone(), None);
        message.outgoing = s.author == user;
        message.reactions = s
            .reactions
            .get(user)
            .map(|emoji| Reaction {
                emoji: emoji.clone(),
                count: 1,
                chosen: true,
                custom: None,
            })
            .into_iter()
            .collect();
        Story {
            message,
            until: s.until,
            can_reply: s.author != user,
            can_react: s.author != user,
            reactions: story_reactions(self.pose)
                .iter()
                .map(|&emoji| emoji.to_owned())
                .collect(),
            can_delete: s.author == user,
            link: format!("https://mock.example/{}/s/{}", s.author, s.id),
        }
    }

    fn post_of(&self, p: &PostData) -> Post {
        let album = (p.media.len() > 1).then(|| p.id.clone());
        let messages = if p.media.is_empty() {
            vec![social_message(
                &format!("{}:0", p.id),
                &p.author,
                p.date,
                &p.text,
                None,
                None,
            )]
        } else {
            p.media
                .iter()
                .enumerate()
                .map(|(i, media)| {
                    let text = if i == 0 { p.text.as_str() } else { "" };
                    social_message(
                        &format!("{}:{i}", p.id),
                        &p.author,
                        p.date,
                        text,
                        Some(media.clone()),
                        album.clone(),
                    )
                })
                .collect()
        };
        Post {
            messages,
            link: format!("https://mock.example/{}/p/{}", p.author, p.id),
        }
    }
}

/// The only emoji a network takes on a story, spelled as it spells them;
/// none where it takes any.
fn story_reactions(pose: Net) -> &'static [&'static str] {
    match pose {
        // WhatsApp has one emoji for a status.
        Net::WhatsApp => &["💚"],
        // Telegram's reactions carry no U+FE0F, and it refuses the others.
        Net::Telegram => &["👍", "❤", "🔥", "🥰", "👏", "😁", "🤔", "🤣", "😢", "🎉"],
        _ => &[],
    }
}

/// A photo, story or post as the page shows a message.
fn social_message(
    id: &str,
    from: &str,
    date: i32,
    text: &str,
    media: Option<Media>,
    album: Option<String>,
) -> Message {
    let media = media.map(|mut media| {
        media.caption = text.to_owned();
        media
    });
    Message {
        id: id.to_owned(),
        text: text.to_owned(),
        label: false,
        typed: None,
        entities: Vec::new(),
        big_emoji: None,
        outgoing: from == A,
        date,
        media,
        sending: None,
        sender: Some(Sender {
            id: format!("user:{from}"),
            name: name_of(from).into(),
        }),
        reply: None,
        forward: None,
        album,
        silent: false,
        edited: false,
        reactions: Vec::new(),
        earlier: Vec::new(),
        deleted: false,
        expired: false,
        expires: None,
        pinned: false,
        thread: None,
        comments: None,
        poll: None,
        location: None,
        contacts: Vec::new(),
        scheduled: None,
        link_preview: None,
        link_media: None,
        carriage: None,
        extras: None,
        service: None,
        unshown: None,
        shared: false,
        views: None,
        author: None,
    }
}

#[async_trait]
impl ProfilePhotos for MockNetwork {
    async fn profile_photos(&self, id: &str, user: &str, _from: Option<&str>) -> Result<PhotoPage> {
        self.read(|state| {
            Self::signed_in(state, id)?;
            Ok(state.photo_page(known(user)?))
        })
    }

    async fn chat_photos(&self, id: &str, chat_id: &str, _from: Option<&str>) -> Result<PhotoPage> {
        let (key, _) = self.chat(id, chat_id)?;
        self.read(|state| {
            let chat = state.chat(&key)?;
            // A private chat's photos are the other person's.
            let owner = match chat.kind {
                ChatKind::Dialog => chat
                    .members
                    .iter()
                    .find(|m| m.as_str() != A)
                    .cloned()
                    .unwrap_or_default(),
                _ => format!("chat:{key}"),
            };
            Ok(state.photo_page(&owner))
        })
    }
}

#[async_trait]
impl Stories for MockNetwork {
    fn tells_of_stories(&self) -> bool {
        self.has(crm_chat_network::vocabulary::STORY_NEWS)
    }

    async fn story_authors(&self, id: &str) -> Result<Vec<StoryAuthor>> {
        self.read(|state| {
            Self::signed_in(state, id)?;
            let mut authors: Vec<StoryAuthor> = [A, B, C]
                .into_iter()
                .filter_map(|user| {
                    let live: Vec<&StoryData> = state.live_stories(user).collect();
                    let newest = live.iter().map(|s| s.date).max()?;
                    let mut person = state.person_for(id, user);
                    if user == A {
                        person.chat_id = None;
                    }
                    Some(StoryAuthor {
                        person,
                        count: live.len() as i32,
                        newest,
                        until: live.iter().map(|s| s.until).max()?,
                        seen: 0,
                    })
                })
                .collect();
            authors.sort_by_key(|a| std::cmp::Reverse(a.newest));
            Ok(authors)
        })
    }

    async fn stories(&self, id: &str, user: &str) -> Result<Vec<Story>> {
        // Only reads: nobody is told.
        self.read(|state| {
            Self::signed_in(state, id)?;
            let user = known(user)?;
            Ok(state
                .live_stories(user)
                .map(|s| state.story_of(s, A))
                .collect())
        })
    }

    async fn reply_to_story(
        &self,
        id: &str,
        user: &str,
        story: &str,
        text: &str,
    ) -> Result<Message> {
        let user = known(user)?;
        self.write(|state| {
            Self::signed_in(state, id)?;
            if !state.live_stories(user).any(|s| s.id == story) {
                return Err(bad(format!("{} has no story {story}", name_of(user))));
            }
            let key = match state.direct_key(user) {
                Some(key) => key,
                None => {
                    let key = keys::STRANGER.to_owned();
                    let mut chat = ChatData::new(&key, ChatKind::Dialog, "", &[A, user], A);
                    chat.dialog = Some("plain".into());
                    state.world.chats.insert(key.clone(), chat);
                    key
                }
            };
            let message = state.post(
                Who::device(id),
                &key,
                None,
                Content::written(state.pose, text),
            )?;
            let chat = state.chat(&key)?;
            let m = chat
                .msg(message)
                .ok_or_else(|| bad("The reply is not there"))?;
            Ok(state.view_message(chat, m, Who::device(id)))
        })
    }

    async fn react_to_story(&self, id: &str, user: &str, story: &str, emoji: &str) -> Result<()> {
        let user = known(user)?;
        self.write(|state| {
            Self::signed_in(state, id)?;
            if emoji.is_empty() && !Stories::undoes_reactions(self) {
                return Err(bad("A story reaction cannot be taken back here"));
            }
            let taken = story_reactions(state.pose);
            if !emoji.is_empty() && !taken.is_empty() && !taken.contains(&emoji) {
                return Err(bad("REACTION_INVALID"));
            }
            let now = state.now();
            let found = state
                .world
                .social
                .stories
                .iter_mut()
                .find(|s| s.id == story && s.author == user && s.until > now)
                .ok_or_else(|| bad(format!("{} has no story {story}", name_of(user))))?;
            if emoji.is_empty() {
                found.reactions.remove(A);
            } else {
                found.reactions.insert(A.into(), emoji.into());
            }
            Ok(())
        })
    }

    fn undoes_reactions(&self) -> bool {
        self.has(crm_chat_network::vocabulary::UNDO_STORY_REACTION)
    }
}

#[async_trait]
impl OwnStories for MockNetwork {
    async fn story_audience(&self, id: &str) -> Result<StoryAudience> {
        self.read(|state| {
            Self::signed_in(state, id)?;
            let choice = |id: &str, label: &str, picks: bool| AudienceChoice {
                id: id.into(),
                label: label.into(),
                picks,
            };
            Ok(StoryAudience {
                choices: vec![
                    choice("contacts", "All my contacts", false),
                    choice("picked", "Only the people I pick", true),
                ],
                chosen: "contacts".into(),
                people: [B, C]
                    .into_iter()
                    .map(|user| Sender {
                        id: user.into(),
                        name: name_of(user).into(),
                    })
                    .collect(),
            })
        })
    }

    async fn post_story(&self, id: &str, story: NewStory) -> Result<Story> {
        self.write(|state| {
            Self::signed_in(state, id)?;
            let text = story.text.trim();
            let only = match story.audience.as_str() {
                "contacts" => BTreeSet::new(),
                "picked" if story.people.is_empty() => {
                    return Err(bad("Nobody would see this story: choose who does"));
                }
                "picked" => story
                    .people
                    .iter()
                    .map(|user| known(user).map(str::to_owned))
                    .collect::<Result<_>>()?,
                _ => return Err(bad("Choose who sees the story")),
            };
            let media = match &story.upload {
                None if text.is_empty() => return Err(bad("The story is empty")),
                None => None,
                Some(upload) if !matches!(upload.kind, MediaKind::Photo | MediaKind::Video) => {
                    return Err(bad("A story takes a photo or a video"));
                }
                Some(upload) => Self::upload_content(state, upload)?.media,
            };
            let date = state.now();
            let made = StoryData {
                id: format!("story:{}", state.social_id()),
                author: A.into(),
                date,
                until: date + STORY_SECONDS,
                text: text.into(),
                media,
                only,
                ..StoryData::default()
            };
            let shown = state.story_of(&made, A);
            state.world.social.stories.push(made);
            Ok(shown)
        })
    }

    async fn delete_story(&self, id: &str, story: &str) -> Result<()> {
        self.write(|state| {
            Self::signed_in(state, id)?;
            let stories = &mut state.world.social.stories;
            let before = stories.len();
            stories.retain(|s| s.id != story || s.author != A);
            if stories.len() == before {
                return Err(bad(format!("A has no story {story}")));
            }
            Ok(())
        })
    }

    async fn story_viewers(&self, id: &str, story: &str) -> Result<ReadBy> {
        self.read(|state| {
            Self::signed_in(state, id)?;
            let found = state
                .live_stories(A)
                .find(|s| s.id == story)
                .ok_or_else(|| bad(format!("A has no story {story}")))?;
            Ok(ReadBy {
                people: found
                    .viewers
                    .iter()
                    .map(|user| PersonAt {
                        reaction: found.reactions.get(user).cloned().unwrap_or_default(),
                        who: Sender {
                            id: user.clone(),
                            name: name_of(user).into(),
                        },
                        at: found.date,
                    })
                    .collect(),
                refusal: String::new(),
            })
        })
    }
}

#[async_trait]
impl Posts for MockNetwork {
    async fn posts(&self, id: &str, user: &str, _from: Option<&str>) -> Result<PostPage> {
        self.read(|state| {
            Self::signed_in(state, id)?;
            let user = known(user)?;
            Ok(PostPage {
                posts: state
                    .world
                    .social
                    .posts
                    .iter()
                    .rev()
                    .filter(|p| p.author == user)
                    .map(|p| state.post_of(p))
                    .collect(),
                next: None,
            })
        })
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Making {
    kind: Kind,
    text: String,
    count: usize,
    /// How long a story is up: a day, unless it says.
    seconds: Option<i32>,
}

impl Default for Making {
    fn default() -> Self {
        Self {
            kind: Kind::Photo,
            text: String::new(),
            count: 3,
            seconds: None,
        }
    }
}

/// The peers' operations of this module (`/peer/<who>/<op>`); `None` for
/// any other.
///
/// | op | body | answers |
/// |---|---|---|
/// | `post_story` | `{kind?: "photo"\|"video"\|"text", text?, seconds?}` | `{id}`: a story up for `seconds`, else for a day |
/// | `take_down_stories` | | `{}`: every story of the peer's goes |
/// | `add_post` | `{kind?: "photo"\|"album"\|"video"\|"text", text?, count?}` | `{id}` |
/// | `add_photo` | | `{id}`: a new profile photo |
/// | `stories_of` | `{user}` | `[{id, text, kind}]`: the stories of `user` up for this peer |
/// | `see_story` | `{id, reaction?}` | the author is told this peer saw it, and gave it the emoji |
/// | `story_views` | | `[{id, text, viewers, reactions}]`: the peer's stories, who was told they saw each, and the emoji on each |
pub(crate) fn peer_op(peer: &MockPeer, op: &str, body: &Value) -> Option<Result<Value>> {
    let user = peer.user();
    let make = || -> Result<Making> {
        serde_json::from_value(body.clone())
            .map_err(|e| bad(format!("Bad arguments for {op}: {e}")))
    };
    let answer = match op {
        "post_story" => make().and_then(|m| {
            peer.network
                .write(|state| Ok(json!({ "id": state.put_up(user, &m) })))
        }),
        "take_down_stories" => peer.network.write(|state| {
            state.world.social.stories.retain(|s| s.author != user);
            state.stories_changed();
            Ok(Value::Null)
        }),
        "add_post" => make().and_then(|m| {
            peer.network
                .write(|state| Ok(json!({ "id": state.add_post(user, m.kind, &m.text, m.count) })))
        }),
        "add_photo" => peer
            .network
            .write(|state| Ok(json!({ "id": state.add_photo(user) }))),
        // The ids of the photos this peer sees: a user's (`user`) or a
        // chat's, by its title (`title`).
        "photos" => peer.network.read(|state| {
            let owner = match (body["user"].as_str(), body["title"].as_str()) {
                (Some(user), _) => user.to_owned(),
                (None, Some(title)) => state
                    .world
                    .chats
                    .iter()
                    .find(|(_, chat)| chat.title == title)
                    .map(|(key, _)| format!("chat:{key}"))
                    .ok_or_else(|| bad(format!("No chat titled {title:?}")))?,
                (None, None) => return Err(bad("photos takes a user or a title")),
            };
            let ids: Vec<&str> = state
                .world
                .social
                .photos
                .get(&owner)
                .map(|photos| photos.iter().map(|p| p.id.as_str()).collect())
                .unwrap_or_default();
            Ok(json!(ids))
        }),
        "stories_of" => Ok(peer.network.read(|state| {
            let author = user_of(body["user"].as_str().unwrap_or(A));
            let up: Vec<Value> = state
                .live_stories(author)
                .filter(|s| s.only.is_empty() || s.only.contains(user))
                .map(|s| {
                    json!({
                        "id": s.id,
                        "text": s.text,
                        "kind": s.media.as_ref().map(|media| media.kind),
                    })
                })
                .collect();
            json!(up)
        })),
        "see_story" => peer.network.write(|state| {
            let id = body["id"].as_str().unwrap_or_default();
            let story = state
                .world
                .social
                .stories
                .iter_mut()
                .find(|s| s.id == id && (s.only.is_empty() || s.only.contains(user)))
                .ok_or_else(|| bad(format!("{} sees no story {id:?}", name_of(user))))?;
            story.viewers.insert(user.to_owned());
            if let Some(emoji) = body["reaction"].as_str() {
                story.reactions.insert(user.to_owned(), emoji.to_owned());
            }
            Ok(Value::Null)
        }),
        "story_views" => Ok(peer.network.read(|state| {
            let views: Vec<Value> = state
                .world
                .social
                .stories
                .iter()
                .filter(|s| s.author == user)
                .map(|s| {
                    json!({
                        "id": s.id,
                        "text": s.text,
                        "viewers": s.viewers,
                        "reactions": s.reactions,
                    })
                })
                .collect();
            json!(views)
        })),
        _ => return None,
    };
    Some(answer)
}

#[cfg(test)]
mod tests {
    use std::time::{SystemTime, UNIX_EPOCH};

    use crm_chat_core::MediaKind;
    use crm_chat_network::Network;
    use crm_chat_network::peer::{Conversation, Peer};
    use serde_json::json;

    use super::*;

    const DIRECT: &str = "a:b";
    const GROUP: &str = "a:g";

    async fn online(name: &str) -> MockNetwork {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.subsec_nanos());
        let dir = std::env::temp_dir().join(format!(
            "crm-chat-mock-stories-{name}-{}-{nanos}",
            std::process::id()
        ));
        let network = MockNetwork::new(dir);
        network
            .write(|state| {
                state.world.settings.connect_ms = 0;
                Ok(())
            })
            .expect("set");
        network.restore().await.expect("restored");
        network
    }

    fn views(peer: &MockPeer) -> Value {
        peer_op(peer, "story_views", &json!({}))
            .expect("an operation")
            .expect("answered")
    }

    #[tokio::test]
    async fn b_and_c_have_stories_newest_author_first() {
        let network = online("authors").await;
        let authors = network.story_authors(A).await.expect("authors");
        let names: Vec<&str> = authors.iter().map(|a| a.person.name.as_str()).collect();
        assert_eq!(names, ["C", "B"]);
        assert_eq!(authors[1].count, 3);
        assert_eq!(authors[1].person.chat_id.as_deref(), Some(DIRECT));
        assert!(authors[1].person.photo.is_some());

        // A new story of B's puts B first.
        let b = network.peer_b();
        peer_op(&b, "post_story", &json!({"kind": "text", "text": "new"}))
            .expect("an operation")
            .expect("posted");
        let authors = network.story_authors(A).await.expect("authors");
        assert_eq!(authors[0].person.user, "b");
        assert_eq!(authors[0].count, 4);
    }

    #[tokio::test]
    async fn watching_stories_tells_nobody() {
        let network = online("unseen").await;
        let stories = network.stories(A, "user:b").await.expect("stories");
        let kinds: Vec<Option<MediaKind>> = stories
            .iter()
            .map(|s| s.message.media.as_ref().map(|m| m.kind))
            .collect();
        assert_eq!(
            kinds,
            [Some(MediaKind::Photo), Some(MediaKind::Video), None]
        );
        assert!(stories.iter().all(|s| s.can_reply && s.can_react));
        for story in &stories {
            if let Some(media) = &story.message.media {
                network.file(A, media.file_id).await.expect("the file");
            }
        }
        let b = network.peer_b();
        let seen = views(&b);
        assert_eq!(seen.as_array().map(Vec::len), Some(3));
        for story in seen.as_array().into_iter().flatten() {
            assert_eq!(story["viewers"], json!([]), "B was told: {story}");
            assert_eq!(story["reactions"], json!({}));
        }
    }

    #[tokio::test]
    async fn a_puts_up_a_story_for_some_and_takes_it_down() {
        let network = online("own").await;
        let new = |text: &str, audience: &str, people: &[&str]| NewStory {
            text: text.into(),
            audience: audience.into(),
            people: people.iter().map(|&user| user.to_owned()).collect(),
            ..NewStory::default()
        };
        for wrong in [
            new("", "contacts", &[]),
            new("hi", "", &[]),
            new("hi", "picked", &[]),
        ] {
            network.post_story(A, wrong).await.expect_err("refused");
        }
        let made = network
            .post_story(A, new("only B", "picked", &["b"]))
            .await
            .expect("posted");
        assert!(made.message.outgoing && made.can_delete && !made.can_reply);
        let id = made.message.id.clone();
        let sees = |peer: &MockPeer| {
            peer_op(peer, "stories_of", &json!({"user": "a"}))
                .expect("an operation")
                .expect("answered")
        };
        let (b, c) = (network.peer_b(), network.third());
        assert_eq!(sees(&b)[0]["text"], "only B");
        assert_eq!(sees(&c), json!([]));
        assert!(peer_op(&c, "see_story", &json!({"id": id}))
            .expect("an operation")
            .is_err());
        peer_op(&b, "see_story", &json!({"id": id, "reaction": "🔥"}))
            .expect("an operation")
            .expect("seen");
        let seen = network.story_viewers(A, &id).await.expect("viewers");
        assert_eq!(seen.people[0].who.name, "B");
        assert_eq!(seen.people[0].reaction, "🔥");
        let authors = network.story_authors(A).await.expect("authors");
        assert_eq!(authors[0].person.relation, Relation::Me);
        network.delete_story(A, &id).await.expect("deleted");
        assert_eq!(sees(&b), json!([]));
        network.delete_story(A, "story:1").await.expect_err("B's");
    }

    #[tokio::test]
    async fn a_story_is_never_marked_as_a_message() {
        let network = online("marks").await;
        let story = network.stories(A, "b").await.expect("stories")[0]
            .message
            .id
            .clone();
        let error = network
            .mark_read(A, DIRECT, std::slice::from_ref(&story))
            .await
            .expect_err("refused");
        assert!(error.text().contains("seen unseen"), "{}", error.text());
    }

    /// Whether `text` reaches `peer` within two seconds.
    async fn arrives(peer: &crate::MockPeer, text: &str) -> bool {
        for _ in 0..100 {
            let got = peer
                .received(&Conversation::Direct)
                .await
                .expect("its view");
            if got.iter().any(|m| m.text == text) {
                return true;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        false
    }

    #[tokio::test]
    async fn a_reply_goes_to_the_chat_with_the_author() {
        let network = online("reply").await;
        let story = network.stories(A, "b").await.expect("stories")[0]
            .message
            .id
            .clone();
        let sent = network
            .reply_to_story(A, "b", &story, "nice story")
            .await
            .expect("replied");
        assert!(sent.outgoing);
        let b = network.peer_b();
        // It reaches B once the network has it, a moment after.
        assert!(arrives(&b, "nice story").await);

        network
            .react_to_story(A, "b", &story, "🔥")
            .await
            .expect("reacted");
        let seen = views(&b);
        assert_eq!(seen[0]["reactions"], json!({"a": "🔥"}));
        let own = |stories: Vec<Story>| stories[0].message.reactions.clone();
        let given = own(network.stories(A, "b").await.expect("stories"));
        assert!(given[0].chosen && given[0].emoji == "🔥");
        // Telegram spells the heart without U+FE0F and has no 😂.
        for wrong in ["❤️", "😂"] {
            let refused = network.react_to_story(A, "b", &story, wrong).await;
            assert!(refused.is_err(), "{wrong}");
        }
        network
            .react_to_story(A, "b", &story, "")
            .await
            .expect("taken back");
        assert!(own(network.stories(A, "b").await.expect("stories")).is_empty());
        assert!(network
            .reply_to_story(A, "b", "story:999", "no")
            .await
            .is_err());
    }

    #[tokio::test]
    async fn a_reply_to_a_stranger_makes_the_chat() {
        let network = online("stranger").await;
        let story = network.stories(A, "c").await.expect("stories")[0]
            .message
            .id
            .clone();
        network
            .reply_to_story(A, "c", &story, "hello C")
            .await
            .expect("replied");
        let c = network.third();
        assert!(arrives(&c, "hello C").await);
    }

    #[tokio::test]
    async fn a_is_told_as_stories_come_and_go() {
        let network = online("news").await;
        let news = || async {
            let events = network.updates(A, false).await.expect("events");
            events
                .iter()
                .filter(|event| matches!(event, LiveEvent::Stories))
                .count()
        };
        let _ = network.updates(A, true).await.expect("first");
        let b = network.peer_b();
        peer_op(&b, "take_down_stories", &json!({}))
            .expect("an op")
            .expect("taken down");
        assert_eq!(news().await, 1);
        assert!(network.stories(A, "b").await.expect("stories").is_empty());
        peer_op(&b, "post_story", &json!({"text": "short", "seconds": 5}))
            .expect("an op")
            .expect("put up");
        assert_eq!(news().await, 1);
        let authors = network.story_authors(A).await.expect("authors");
        let author = authors.iter().find(|one| one.person.user == B);
        let author = author.expect("B has one");
        assert_eq!((author.count, author.until - author.newest), (1, 5));
    }

    #[tokio::test]
    async fn stories_go_after_a_day() {
        let network = online("expiry").await;
        network
            .write(|state| {
                state.world.clock_offset += i64::from(STORY_SECONDS) + 60;
                Ok(())
            })
            .expect("later");
        assert!(network.story_authors(A).await.expect("authors").is_empty());
        assert!(network.stories(A, "b").await.expect("stories").is_empty());
    }

    #[tokio::test]
    async fn b_has_posts_newest_first() {
        let network = online("posts").await;
        let page = network.posts(A, "b", None).await.expect("posts");
        let shape: Vec<(usize, &str)> = page
            .posts
            .iter()
            .map(|p| (p.messages.len(), p.messages[0].text.as_str()))
            .collect();
        assert_eq!(
            shape,
            [
                (1, "B's text post"),
                (1, "B's video post"),
                (3, "B's album post"),
                (1, "B's photo post"),
            ]
        );
        let album = &page.posts[2];
        assert!(album.messages.iter().all(|m| m.album.is_some()));
        assert!(album.link.starts_with("https://mock.example/b/p/"));
        assert!(
            network
                .posts(A, "c", None)
                .await
                .expect("posts")
                .posts
                .is_empty()
        );
    }

    #[tokio::test]
    async fn profile_photos_of_people_and_chats() {
        let network = online("photos").await;
        let b = network.profile_photos(A, "b", None).await.expect("photos");
        assert_eq!(b.photos.len(), 3);
        assert!(
            b.photos
                .iter()
                .all(|m| m.media.as_ref().map(|m| m.kind) == Some(MediaKind::Photo))
        );
        let direct = network.chat_photos(A, DIRECT, None).await.expect("photos");
        assert_eq!(direct, b);
        let group = network.chat_photos(A, GROUP, None).await.expect("photos");
        assert_eq!(group.photos.len(), 2);
        let peer = network.peer_b();
        peer_op(&peer, "add_photo", &json!({}))
            .expect("an operation")
            .expect("added");
        let b = network.profile_photos(A, "b", None).await.expect("photos");
        assert_eq!(b.photos.len(), 4);
    }
}
