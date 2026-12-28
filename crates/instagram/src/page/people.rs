//! People, profile photos, stories and posts for the page: the client's
//! answers (`crate::people`) as the page's `Person`, `Story` and `Post`,
//! their pictures and videos as this account's files.

use std::collections::HashMap;

use crm_chat_core as core;

use super::{clamp, lock, picture_key, Accounts, ChatKind, File, Live};
use crate::api::{Friendship, IgUser, MediaItem};
use crate::people::Relate;

/// Instagram's site, where a person's, story's or post's page is.
const SITE: &str = "https://www.instagram.com";
/// How long a story is up, in seconds.
const STORY_LIFE: i64 = 24 * 60 * 60;
/// How long a bio is good for without asking again.
pub(super) const BIO_GOOD_FOR: std::time::Duration = std::time::Duration::from_secs(5 * 60);

/// What this account is to someone, and what it can do about it.
fn relation(me: bool, friendship: Option<Friendship>) -> (core::Relation, Vec<core::PersonAction>) {
    use core::PersonAction as Do;
    if me {
        return (core::Relation::Me, Vec::new());
    }
    let friendship = friendship.unwrap_or_default();
    if friendship.blocking {
        return (core::Relation::Blocked, vec![Do::Unblock]);
    }
    let mut actions = Vec::new();
    if friendship.incoming_request {
        actions.extend([Do::Accept, Do::Decline]);
    }
    let relation = if friendship.following {
        actions.push(Do::Unfollow);
        core::Relation::Following
    } else if friendship.outgoing_request {
        actions.push(Do::Cancel);
        core::Relation::Asked
    } else {
        actions.push(Do::Follow);
        if friendship.incoming_request {
            core::Relation::Asks
        } else {
            core::Relation::None
        }
    };
    actions.push(Do::Block);
    (relation, actions)
}

impl Live {
    /// A picture's file, by its address without the signature.
    pub(super) fn picture(&self, url: Option<&str>) -> Option<i32> {
        let url = url.filter(|url| !url.is_empty())?;
        let key = picture_key(url)?;
        lock(&self.files)
            .id(File {
                key,
                url: url.to_owned(),
                from: None,
            })
            .ok()
    }

    /// Someone as the page shows them.
    fn person(&self, user: &IgUser) -> core::Person {
        if !user.username.is_empty() {
            lock(&self.usernames).insert(user.pk.clone(), user.username.clone());
        }
        let (me, chat_id) = {
            let overview = lock(&self.overview);
            let chat = overview
                .chats
                .iter()
                .find(|chat| {
                    chat.kind == ChatKind::Dialog
                        && chat
                            .members
                            .first()
                            .is_some_and(|member| member.id == user.pk)
                })
                .map(|chat| super::namespaced(&self.id, &chat.id));
            (overview.user_id == user.pk, chat)
        };
        let (relation, actions) = relation(me, user.friendship_status);
        let name = user
            .full_name
            .clone()
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| user.username.clone());
        core::Person {
            user: user.pk.clone(),
            name,
            username: user.username.clone(),
            photo: self.picture(user.profile_pic_url.as_deref()),
            link: if user.username.is_empty() {
                String::new()
            } else {
                format!("{SITE}/{}/", user.username)
            },
            relation,
            actions,
            chat_id,
            private: user.is_private.unwrap_or(false),
            ..core::Person::default()
        }
    }

    /// Someone's bio, from Instagram or as it answered a while ago. Without
    /// one the rest of the profile still shows.
    async fn bio(&self, user: &str) -> String {
        if let Some(bio) = self.bios.get(user) {
            return bio;
        }
        let Ok(client) = self.client() else {
            return String::new();
        };
        match client.bio(user).await {
            Ok(bio) => {
                self.bios.keep(user, bio.clone());
                bio
            }
            Err(error) => {
                tracing::warn!("Instagram gave no bio: {error}");
                String::new()
            }
        }
    }

    /// A post's or story's media as page messages, one for each photo or
    /// video of an album; `key` names their files.
    fn media_messages(
        &self,
        key: &str,
        item: &MediaItem,
        sender: &core::Sender,
    ) -> Vec<core::Message> {
        let parts: Vec<&MediaItem> = match &item.carousel_media {
            Some(children) if !children.is_empty() => children.iter().collect(),
            _ => vec![item],
        };
        let text = item
            .caption
            .as_ref()
            .map(|caption| caption.text.clone())
            .unwrap_or_default();
        let album = (parts.len() > 1).then(|| item.pk.clone());
        parts
            .iter()
            .enumerate()
            .filter_map(|(index, part)| {
                let media = self.media_of(&format!("{key}#{index}"), part)?;
                Some(core::Message {
                    id: if index == 0 {
                        item.pk.clone()
                    } else {
                        format!("{}#{index}", item.pk)
                    },
                    text: if index == 0 {
                        text.clone()
                    } else {
                        String::new()
                    },
                    date: clamp(item.taken_at),
                    sender: Some(sender.clone()),
                    media: Some(media),
                    album: album.clone(),
                    ..core::Message::default()
                })
            })
            .collect()
    }

    /// One photo or video as a file of this account's.
    fn media_of(&self, key: &str, part: &MediaItem) -> Option<core::Media> {
        let picture = part
            .image_versions2
            .as_ref()
            .and_then(|versions| versions.candidates.first());
        let video = part
            .video_versions
            .as_ref()
            .and_then(|versions| versions.first())
            .filter(|_| part.media_type == 2);
        let (kind, url, mime) = match video {
            Some(video) => (core::MediaKind::Video, video.url.clone(), "video/mp4"),
            None => (core::MediaKind::Photo, picture?.url.clone(), "image/jpeg"),
        };
        let file_id = lock(&self.files)
            .id(File {
                key: key.to_owned(),
                url,
                from: None,
            })
            .ok()?;
        let thumb_file_id = match (video, picture) {
            (Some(_), Some(picture)) => lock(&self.files)
                .id(File {
                    key: format!("{key}#thumb"),
                    url: picture.url.clone(),
                    from: None,
                })
                .ok(),
            _ => None,
        };
        let size = |original: Option<i64>, candidate: Option<i64>| {
            i32::try_from(original.or(candidate).unwrap_or(0)).unwrap_or(0)
        };
        Some(core::Media {
            kind,
            file_id,
            thumb_file_id,
            mini: None,
            width: size(part.original_width, picture.map(|p| p.width)),
            height: size(part.original_height, picture.map(|p| p.height)),
            duration: part
                .video_duration
                .map_or(0, |seconds| seconds.round() as i32),
            name: String::new(),
            mime: mime.to_owned(),
            size: 0,
            caption: String::new(),
            secret: false,
            spoiler: false,
            destruct: None,
            kept: false,
            waveform: Vec::new(),
            destroyed: false,
            set_id: None,
            listened: false,
        })
    }

    /// The page of the one photo at `url`, whose file is named by `key`.
    fn one_photo(
        &self,
        url: Option<String>,
        of: &str,
        key: &str,
        sender: &core::Sender,
    ) -> core::PhotoPage {
        let Some(url) = url else {
            return core::PhotoPage::default();
        };
        let item = MediaItem {
            pk: format!("photo:{of}"),
            code: None,
            media_type: 1,
            taken_at: 0,
            expiring_at: None,
            image_versions2: Some(crate::api::Candidates {
                candidates: vec![crate::api::Candidate {
                    url,
                    width: 0,
                    height: 0,
                }],
            }),
            video_versions: None,
            video_duration: None,
            original_width: None,
            original_height: None,
            caption: None,
            carousel_media: None,
            can_reply: None,
        };
        core::PhotoPage {
            photos: self.media_messages(key, &item, sender),
            next: None,
        }
    }

    fn sender_of(&self, user: &IgUser) -> core::Sender {
        core::Sender {
            id: user.pk.clone(),
            name: user
                .full_name
                .clone()
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| user.username.clone()),
        }
    }
}

impl Accounts {
    /// The people Instagram's search box finds.
    pub async fn find_people(&self, id: &str, query: &str) -> Result<Vec<core::Person>, String> {
        let live = self.live(id).await?;
        if query.trim().is_empty() {
            return Ok(Vec::new());
        }
        let found = live
            .client()?
            .find_people(query.trim())
            .await
            .map_err(super::shown)?;
        Ok(found.iter().map(|user| live.person(user)).collect())
    }

    /// Someone as their card shows them now.
    pub async fn person(&self, id: &str, user: &str) -> Result<core::Person, String> {
        let live = self.live(id).await?;
        let client = live.client()?;
        let (found, bio) = tokio::join!(client.person(user), live.bio(user));
        let mut person = live.person(&found.map_err(super::shown)?);
        person.bio = bio;
        Ok(person)
    }

    /// Who a dialog is with.
    pub async fn person_of_chat(
        &self,
        id: &str,
        chat_id: &str,
    ) -> Result<Option<core::Person>, String> {
        let live = self.live(id).await?;
        let thread = super::local(id, chat_id)?;
        let member = lock(&live.overview)
            .chats
            .iter()
            .find(|chat| chat.id == thread && chat.kind == ChatKind::Dialog)
            .and_then(|chat| chat.members.first().cloned());
        match member {
            Some(member) => self.person(id, &member.id).await.map(Some),
            None => Ok(None),
        }
    }

    /// Who is in a group, this account last.
    pub async fn group_members(&self, id: &str, chat_id: &str) -> Result<core::MemberPage, String> {
        let live = self.live(id).await?;
        let thread = super::local(id, chat_id)?;
        let mut people = live.group(thread)?.members;
        people.push(live.myself());
        // Offline the people are listed all the same.
        let admins = match live.group_and_admins(thread).await {
            Ok((_, admins)) => admins,
            Err(_) => Vec::new(),
        };
        let member = |user: crate::model::User| core::GroupMember {
            role: if admins.contains(&user.id) {
                core::MemberRole::Admin
            } else {
                core::MemberRole::Member
            },
            person: live.person(&IgUser {
                pk: user.id,
                username: user.username,
                full_name: Some(user.name),
                profile_pic_url: user.picture,
                ..IgUser::default()
            }),
        };
        let mut members: Vec<_> = people.into_iter().map(member).collect();
        for member in &mut members {
            // The inbox does not say who is followed; their own profile does.
            member.person.actions.clear();
        }
        Ok(core::MemberPage::whole(members))
    }

    /// Follows, unfollows, takes a request back or answers one; blocks and
    /// unblocks.
    pub async fn relate(
        &self,
        id: &str,
        user: &str,
        action: core::PersonAction,
    ) -> Result<core::Person, String> {
        use core::PersonAction as Do;
        let live = self.live(id).await?;
        let how = match action {
            Do::Follow | Do::Add => Relate::Follow,
            Do::Unfollow | Do::Cancel | Do::Remove => Relate::Unfollow,
            Do::Accept => Relate::Approve,
            Do::Decline => Relate::Ignore,
            Do::Block => Relate::Block,
            Do::Unblock => Relate::Unblock,
        };
        let client = live.client()?;
        client.relate(user, how).await.map_err(super::shown)?;
        let now = client.person(user).await.map_err(super::shown)?;
        let mut person = live.person(&now);
        person.bio = live.bio(user).await;
        Ok(person)
    }

    /// Those who asked to follow this account.
    pub async fn people_asking(&self, id: &str) -> Result<Vec<core::Person>, String> {
        let live = self.live(id).await?;
        let asking = live
            .client()?
            .follow_requests()
            .await
            .map_err(super::shown)?;
        Ok(asking
            .into_iter()
            .map(|mut user| {
                // The list is of those who asked: what they are is known.
                let mut friendship = user.friendship_status.unwrap_or_default();
                friendship.incoming_request = true;
                user.friendship_status = Some(friendship);
                live.person(&user)
            })
            .collect())
    }

    /// The dialog with someone. Instagram makes one with the first
    /// message only, and this client sends none by itself.
    pub async fn person_chat(&self, id: &str, user: &str) -> Result<core::ChatPreview, String> {
        let live = self.live(id).await?;
        let thread = lock(&live.overview)
            .chats
            .iter()
            .find(|chat| {
                chat.kind == ChatKind::Dialog
                    && chat.members.first().is_some_and(|member| member.id == user)
            })
            .map(|chat| chat.id.clone());
        let thread = thread.ok_or(
            "There is no chat with them yet: Instagram makes one with the first message, \
             written in Instagram",
        )?;
        let previews = live.previews();
        let wanted = super::namespaced(id, &thread);
        previews
            .into_iter()
            .find(|row| row.id == wanted)
            .ok_or_else(|| "the chat is not listed".to_owned())
    }

    /// Someone's profile photo, large: Instagram keeps only the current
    /// one.
    pub async fn profile_photos(
        &self,
        id: &str,
        user: &str,
        from: Option<&str>,
    ) -> Result<core::PhotoPage, String> {
        let live = self.live(id).await?;
        if from.is_some() {
            return Ok(core::PhotoPage::default());
        }
        let found = live.client()?.person(user).await.map_err(super::shown)?;
        let url = found
            .hd_profile_pic_url_info
            .as_ref()
            .map(|info| info.url.clone())
            .or_else(|| found.profile_pic_url.clone());
        let sender = live.sender_of(&found);
        Ok(live.one_photo(url, &found.pk, &format!("profile:{}", found.pk), &sender))
    }

    /// A group's own photo; none for a group without one.
    pub async fn chat_photos(
        &self,
        id: &str,
        chat_id: &str,
        from: Option<&str>,
    ) -> Result<core::PhotoPage, String> {
        let live = self.live(id).await?;
        let thread = super::local(id, chat_id)?;
        let chat = lock(&live.overview)
            .chats
            .iter()
            .find(|chat| chat.id == thread && chat.kind == ChatKind::Group)
            .cloned();
        let (Some(chat), None) = (chat, from) else {
            return Ok(core::PhotoPage::default());
        };
        let Some(key) = chat.picture.as_deref().and_then(picture_key) else {
            return Ok(core::PhotoPage::default());
        };
        let sender = core::Sender {
            id: String::new(),
            name: chat.title.clone(),
        };
        Ok(live.one_photo(chat.picture, thread, &key, &sender))
    }

    /// Everyone this account sees stories of, as the tray lists them.
    pub async fn story_authors(&self, id: &str) -> Result<Vec<core::StoryAuthor>, String> {
        let live = self.live(id).await?;
        let tray = live.client()?.story_tray().await.map_err(super::shown)?;
        Ok(tray
            .iter()
            .filter(|reel| {
                reel.reel_type
                    .as_deref()
                    .is_none_or(|kind| kind == "user_reel")
            })
            .map(|reel| core::StoryAuthor {
                person: live.person(&reel.user),
                count: 0,
                newest: clamp(reel.latest_reel_media.unwrap_or(0)),
                until: reel
                    .latest_reel_media
                    .map_or(0, |posted| clamp(posted + STORY_LIFE)),
                seen: clamp(reel.seen.unwrap_or(0)),
            })
            .collect())
    }

    /// Someone's stories, oldest first, never marked seen.
    pub async fn stories(&self, id: &str, user: &str) -> Result<Vec<core::Story>, String> {
        let live = self.live(id).await?;
        let items = live.client()?.stories(user).await.map_err(super::shown)?;
        let username = lock(&live.usernames).get(user).cloned();
        let author = IgUser {
            pk: user.to_owned(),
            username: username.clone().unwrap_or_default(),
            ..IgUser::default()
        };
        let sender = live.sender_of(&author);
        let given: HashMap<String, String> = lock(&live.overview)
            .story_reactions
            .iter()
            .map(|(story, given)| (story.clone(), given.emoji.clone()))
            .collect();
        let mut stories: Vec<core::Story> = items
            .iter()
            .filter_map(|item| {
                let mut message = live
                    .media_messages(&format!("story:{}", item.pk), item, &sender)
                    .into_iter()
                    .next()?;
                if let Some(emoji) = given.get(&item.pk) {
                    message.reactions = vec![core::Reaction {
                        emoji: emoji.clone(),
                        count: 1,
                        chosen: true,
                        ..core::Reaction::default()
                    }];
                }
                Some(core::Story {
                    message,
                    until: clamp(item.expiring_at.unwrap_or(0)),
                    can_reply: item.can_reply != Some(false),
                    can_react: item.can_reply != Some(false),
                    reactions: Vec::new(),
                    can_delete: false,
                    link: match &username {
                        Some(name) => format!("{SITE}/stories/{name}/{}/", item.pk),
                        None => String::new(),
                    },
                })
            })
            .collect();
        stories.sort_by_key(|story| story.message.date);
        Ok(stories)
    }

    /// Answers a story in a DM to its author: words, or an emoji
    /// (`emoji`). The author sees that this account saw it; nothing else
    /// tells them.
    pub async fn answer_story(
        &self,
        id: &str,
        user: &str,
        story: &str,
        text: Option<&str>,
        emoji: Option<&str>,
    ) -> Result<core::Message, String> {
        let live = self.live(id).await?;
        let valid = |value: &str| !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit());
        if !valid(user) || !valid(story) {
            return Err("not an Instagram story".into());
        }
        let (message_id, at_ms) = live
            .client()?
            .reply_to_story(user, story, text, emoji)
            .await
            .map_err(super::shown)?;
        if let Some(emoji) = emoji {
            lock(&live.overview).note_story_reaction(story, emoji, super::now());
            live.save(true);
        }
        let me = live.me();
        let name = lock(&live.overview).name_of(&me);
        Ok(core::Message {
            id: message_id,
            text: text.or(emoji).unwrap_or_default().to_owned(),
            outgoing: true,
            date: clamp(at_ms / 1000),
            sender: Some(core::Sender { name, id: me }),
            ..core::Message::default()
        })
    }

    /// A page of someone's posts, newest first.
    pub async fn posts(
        &self,
        id: &str,
        user: &str,
        from: Option<&str>,
    ) -> Result<core::PostPage, String> {
        let live = self.live(id).await?;
        let client = live.client()?;
        let known = lock(&live.usernames).get(user).cloned();
        let author = match known {
            Some(username) => IgUser {
                pk: user.to_owned(),
                username,
                ..IgUser::default()
            },
            None => client.person(user).await.map_err(super::shown)?,
        };
        if author.username.is_empty() {
            return Err("Instagram did not say who this is".into());
        }
        let page = client
            .posts(&author.username, from)
            .await
            .map_err(super::shown)?;
        let sender = live.sender_of(&author);
        Ok(core::PostPage {
            posts: page
                .posts
                .iter()
                .map(|item| core::Post {
                    messages: live.media_messages(&format!("post:{}", item.pk), item, &sender),
                    link: item
                        .code
                        .as_ref()
                        .map(|code| format!("{SITE}/p/{code}/"))
                        .unwrap_or_default(),
                })
                .collect(),
            next: page.next,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn friendship(f: impl FnOnce(&mut Friendship)) -> Option<Friendship> {
        let mut friendship = Friendship::default();
        f(&mut friendship);
        Some(friendship)
    }

    #[test]
    fn what_this_account_is_to_someone() {
        use crm_chat_core::PersonAction as Do;
        use crm_chat_core::Relation as R;
        assert_eq!(relation(true, None), (R::Me, vec![]));
        assert_eq!(
            relation(false, None),
            (R::None, vec![Do::Follow, Do::Block])
        );
        assert_eq!(
            relation(false, friendship(|f| f.following = true)),
            (R::Following, vec![Do::Unfollow, Do::Block])
        );
        assert_eq!(
            relation(false, friendship(|f| f.outgoing_request = true)),
            (R::Asked, vec![Do::Cancel, Do::Block])
        );
        assert_eq!(
            relation(false, friendship(|f| f.incoming_request = true)),
            (
                R::Asks,
                vec![Do::Accept, Do::Decline, Do::Follow, Do::Block]
            )
        );
        assert_eq!(
            relation(false, friendship(|f| f.blocking = true)),
            (R::Blocked, vec![Do::Unblock])
        );
    }
}
