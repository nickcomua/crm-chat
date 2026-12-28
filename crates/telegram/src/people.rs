//! People (`docs/plans/people.md`): finding someone on Telegram, adding
//! them to the contacts or blocking them, the chat with them, which of the
//! person's numbers are on Telegram, profile photos, stories and the
//! stories kept on a profile (Telegram's "posts" of a person).
//!
//! What Telegram's own apps ask at each tap, from TDLib's API
//! (`td_api.tl`, 1.8.61):
//!
//! - Finding: `searchUserByPhoneNumber` for a number, `searchContacts` and
//!   `searchPublicChats` for a name or username. Only users are people;
//!   public groups and channels are the chat search's.
//! - Matching numbers: `searchUserByPhoneNumber` one number at a time.
//!   `importContacts` would answer more at once, but it adds every number
//!   found to the account's contacts, which the person did not ask for.
//!   Each number is asked once per run of the app ([`Phones`]); a flood
//!   wait of Telegram's is waited out when short, and said otherwise.
//! - Adding and removing: `addContact` (the number is not shared, unless
//!   the person shares it in Telegram) and `removeContacts`; blocking:
//!   `setMessageSenderBlockList`. Telegram has no friend requests and no
//!   following of users, so nobody asks this account anything.
//! - Stories are never marked seen. TDLib counts a view only through
//!   `openStory` (and `readStories` underneath it), which this client never
//!   calls; the list (`loadActiveStories`, `getChatActiveStories`), a story
//!   (`getStory`) and its file (`downloadFile`) tell the poster nothing.
//!   A reply is a message answering the story (`inputMessageReplyToStory`),
//!   a reaction `setStoryReaction`: both are the person's tap, and both
//!   show the poster that this account saw the story.
//! - Posts: Telegram users post nothing to a profile but the stories they
//!   keep there (`getChatPostedToChatPageStories`), so those are a
//!   person's posts, each one story.

use std::collections::HashMap;
use std::time::Duration;

use crm_chat_core::{
    ChatPreview, Contact, ContactMatch, GroupMember, MemberPage, MemberRole, Message, Person,
    PersonAction, PhotoPage, Post, PostPage, Reaction, Relation, Story, StoryAuthor,
};
use tdlib_rs::enums::{self, ChatType, MessageContent};
use tdlib_rs::{functions, types};

use crate::actions::{offered, reaction_emoji};
use crate::media;
use crate::places::{digits, international, user_id, user_ref};
use crate::rights::row;
use crate::schedule::SendOptions;
use crate::{public_error, rich, rt, Client, Shared};

/// Active stories by the chat that posted them, per TDLib client.
pub(crate) type ActiveStories = HashMap<i32, HashMap<i64, types::ChatActiveStories>>;

/// Whom a number was found to be (`None`: nobody), per TDLib client.
pub(crate) type Phones = HashMap<(i32, String), Option<i64>>;

/// People asked for at once in a search.
const FOUND_LIMIT: i32 = 20;
/// Photos per page.
const PHOTO_PAGE: i32 = 20;
/// Members of a supergroup per page; Telegram gives 200 at most.
const MEMBER_PAGE: i32 = 100;
/// Profile stories per page.
const POST_PAGE: i32 = 20;
/// Pages of active stories asked for at most in one go.
const STORY_PAGES: usize = 10;
/// The longest flood wait sat out while matching numbers; a longer one is
/// the person's to wait (the error names it).
const LONGEST_WAIT: Duration = Duration::from_secs(30);

/// Keeps what TDLib says of a chat's active stories (`updateChatActiveStories`).
pub(crate) fn record(shared: &Shared, client_id: i32, stories: types::ChatActiveStories) {
    let chat_id = stories.chat_id;
    let now = rings(&stories);
    let before = {
        let mut all = shared.stories.lock().expect("stories");
        let chats = all.entry(client_id).or_default();
        if stories.stories.is_empty() {
            chats.remove(&chat_id)
        } else {
            chats.insert(chat_id, stories)
        }
    };
    if before.as_ref().and_then(rings) != now {
        crate::live::stories_changed(shared, client_id);
    }
}

/// What the page knows of someone's stories ([`StoryAuthor`]): how many there
/// are, when the newest was posted, and the newest seen on any of the
/// account's devices. `None` for whom it does not list.
fn rings(list: &types::ChatActiveStories) -> Option<(i32, i32, i32)> {
    let shown = || list.stories.iter().filter(|story| !story.is_live);
    let newest = shown().map(|story| story.date).max()?;
    let seen = shown()
        .filter(|story| story.story_id <= list.max_read_story_id)
        .map(|story| story.date)
        .max();
    let count = i32::try_from(shown().count()).unwrap_or(i32::MAX);
    matches!(list.list, Some(enums::StoryList::Main)).then_some((count, newest, seen.unwrap_or(0)))
}

/// Who a person id of this crate names: a user (`user:<id>`) or a chat that
/// posts stories, a channel (`chat:<id>`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Who {
    User(i64),
    Chat(i64),
}

fn who(user: &str) -> Result<Who, String> {
    if let Some(user) = user_id(user) {
        return Ok(Who::User(user));
    }
    if let Some(chat) = user.strip_prefix("chat:").and_then(|id| id.parse().ok()) {
        return Ok(Who::Chat(chat));
    }
    user.parse::<i64>()
        .map(Who::User)
        .map_err(|_| "This is nobody on Telegram".to_owned())
}

/// Whom a note is about: Telegram keeps notes on people, not on the chats
/// that post as someone.
fn noted(user: &str) -> Result<i64, String> {
    match who(user)? {
        Who::User(user) => Ok(user),
        Who::Chat(_) => Err("Telegram keeps notes on people only".into()),
    }
}

pub(crate) fn chat_ref(chat_id: i64) -> String {
    format!("chat:{chat_id}")
}

/// What this account may do about a user it is `relation` to.
fn actions(relation: Relation, kind: &enums::UserType) -> Vec<PersonAction> {
    match (relation, kind) {
        (Relation::Me, _) | (_, enums::UserType::Deleted) => Vec::new(),
        (Relation::Blocked, _) => vec![PersonAction::Unblock],
        // A bot is never a contact.
        (_, enums::UserType::Bot(_)) => vec![PersonAction::Block],
        (Relation::Friend, _) => vec![PersonAction::Remove, PersonAction::Block],
        _ => vec![PersonAction::Add, PersonAction::Block],
    }
}

/// What only a user's full info (`getUserFullInfo`) says of them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Full {
    blocked: bool,
    bio: String,
}

impl Full {
    fn of(info: &types::UserFullInfo) -> Self {
        Self {
            blocked: info.block_list.is_some(),
            bio: info
                .bio
                .as_ref()
                .map(|bio| bio.text.clone())
                .unwrap_or_default(),
        }
    }
}

/// A user as a person. `full` adds the bio and whether they are blocked,
/// which the user alone does not say.
fn person_of(user: &types::User, me: i64, full: Option<&Full>, chat_id: Option<String>) -> Person {
    let username = user
        .usernames
        .as_ref()
        .and_then(|names| names.active_usernames.first())
        .cloned()
        .unwrap_or_default();
    let relation = if user.id == me {
        Relation::Me
    } else if full.is_some_and(|full| full.blocked) {
        Relation::Blocked
    } else if user.is_contact {
        Relation::Friend
    } else {
        Relation::None
    };
    let name = format!("{} {}", user.first_name, user.last_name)
        .trim()
        .to_owned();
    Person {
        user: user_ref(user.id),
        name: if name.is_empty() {
            username.clone()
        } else {
            name
        },
        link: if username.is_empty() {
            String::new()
        } else {
            format!("https://t.me/{username}")
        },
        username,
        phones: Some(international(&user.phone_number))
            .filter(|phone| !phone.is_empty())
            .into_iter()
            .collect(),
        emails: Vec::new(),
        bio: full.map(|full| full.bio.clone()).unwrap_or_default(),
        photo: user.profile_photo.as_ref().map(|photo| photo.small.id),
        mini: user
            .profile_photo
            .as_ref()
            .and_then(|photo| photo.minithumbnail.as_ref())
            .map(|mini| mini.data.clone()),
        actions: actions(relation, &user.r#type),
        relation,
        chat_id,
        private: false,
    }
}

/// A channel (or group) that posts stories, as a person: nothing to do
/// about it here but look.
fn person_of_chat(account: &str, chat: &types::Chat, username: String) -> Person {
    Person {
        user: chat_ref(chat.id),
        name: chat.title.clone(),
        link: if username.is_empty() {
            String::new()
        } else {
            format!("https://t.me/{username}")
        },
        username,
        photo: chat.photo.as_ref().map(|photo| photo.small.id),
        mini: chat
            .photo
            .as_ref()
            .and_then(|photo| photo.minithumbnail.as_ref())
            .map(|mini| mini.data.clone()),
        chat_id: Some(format!("{account}:{}", chat.id)),
        ..Person::default()
    }
}

/// What a member is in their group; `None` for who is not in it.
fn role_of(status: &enums::ChatMemberStatus) -> Option<MemberRole> {
    match status {
        enums::ChatMemberStatus::Creator(creator) => creator.is_member.then_some(MemberRole::Owner),
        enums::ChatMemberStatus::Administrator(_) => Some(MemberRole::Admin),
        enums::ChatMemberStatus::Member(_) => Some(MemberRole::Member),
        enums::ChatMemberStatus::Restricted(restricted) => {
            restricted.is_member.then_some(MemberRole::Member)
        }
        enums::ChatMemberStatus::Left | enums::ChatMemberStatus::Banned(_) => None,
    }
}

/// Whether a query is a phone number rather than a name.
fn is_number(query: &str) -> bool {
    let digits = query.chars().filter(char::is_ascii_digit).count();
    digits >= 7
        && query
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '+' | ' ' | '-' | '(' | ')' | '.'))
}

/// A profile photo as a message: its largest size, or its video when it
/// moves.
fn photo_message(photo: &types::ChatPhoto, id: String) -> Option<Message> {
    let media = match &photo.animation {
        Some(animation) => crm_chat_core::Media {
            thumb_file_id: photo.sizes.last().map(|size| size.photo.id),
            ..media::media(
                crm_chat_core::MediaKind::Video,
                &animation.file,
                None,
                photo.minithumbnail.as_ref(),
                (animation.length, animation.length, 0),
                String::new(),
                "video/mp4".into(),
                &media::no_caption(),
            )
        },
        None => media::photo(
            &types::Photo {
                has_stickers: false,
                minithumbnail: photo.minithumbnail.clone(),
                sizes: photo.sizes.clone(),
            },
            &media::no_caption(),
        )?,
    };
    Some(Message {
        id,
        date: photo.added_date,
        media: Some(media),
        ..Message::default()
    })
}

/// A story's media and words as a message; `None` for a live story or one
/// this TDLib cannot show.
pub(crate) fn story_media(story: &types::Story) -> Option<crm_chat_core::Media> {
    Some(match &story.content {
        enums::StoryContent::Photo(photo) => media::photo(&photo.photo, &story.caption)?,
        enums::StoryContent::Video(video) => {
            let video = &video.video;
            media::media(
                crm_chat_core::MediaKind::Video,
                &video.video,
                video.thumbnail.as_ref(),
                video.minithumbnail.as_ref(),
                (video.width, video.height, video.duration.ceil() as i32),
                String::new(),
                "video/mp4".into(),
                &story.caption,
            )
        }
        _ => return None,
    })
}

/// A story as a message.
fn story_message(story: &types::Story, me: i64) -> Option<Message> {
    let media = story_media(story)?;
    Some(Message {
        id: story.id.to_string(),
        text: story.caption.text.clone(),
        entities: rich::entities(&story.caption),
        outgoing: story.poster_chat_id == me,
        date: story.date,
        media: Some(media),
        reactions: story
            .chosen_reaction_type
            .iter()
            .filter_map(given)
            .collect(),
        ..Message::default()
    })
}

/// This account's own reaction to a story.
fn given(reaction: &enums::ReactionType) -> Option<Reaction> {
    let (emoji, custom) = match reaction {
        enums::ReactionType::Emoji(emoji) => (emoji.emoji.clone(), None),
        enums::ReactionType::CustomEmoji(custom) => {
            (String::new(), Some(custom.custom_emoji_id.to_string()))
        }
        enums::ReactionType::Paid => return None,
    };
    Some(Reaction {
        emoji,
        count: 1,
        chosen: true,
        custom,
    })
}

/// A story as the page shows it, with the reactions it takes. Telegram does not say when an active
/// story goes (its poster chose 6 to 48 hours), so `until` stays 0.
fn story_of(story: &types::Story, me: i64, username: &str, takes: &[String]) -> Option<Story> {
    let message = story_message(story, me)?;
    let own = story.poster_chat_id == me;
    Some(Story {
        message,
        until: 0,
        can_reply: story.can_be_replied && !own,
        can_react: !own,
        reactions: if own { Vec::new() } else { takes.to_vec() },
        can_delete: false,
        link: if username.is_empty() {
            String::new()
        } else {
            format!("https://t.me/{username}/s/{}", story.id)
        },
    })
}

impl Client {
    /// Someone by their user id, with what only their full info says when
    /// `full`.
    async fn user_person(
        &self,
        id: &str,
        client_id: i32,
        user: i64,
        full: bool,
    ) -> Result<Person, String> {
        let enums::User::User(found) = functions::get_user(user, client_id)
            .await
            .map_err(public_error)?;
        let info = if full {
            match functions::get_user_full_info(user, client_id).await {
                Ok(enums::UserFullInfo::UserFullInfo(info)) => Some(Full::of(&info)),
                Err(error) => return Err(public_error(error)),
            }
        } else {
            None
        };
        // A private chat's id is its user's (TDLib); it is in the chat list
        // when it has a place there.
        let chat_id = match functions::get_chat(user, client_id).await {
            Ok(enums::Chat::Chat(chat))
                if !chat.positions.is_empty() || chat.last_message.is_some() =>
            {
                Some(format!("{id}:{}", chat.id))
            }
            _ => None,
        };
        let me = self.me_id(client_id).await;
        Ok(person_of(&found, me, info.as_ref(), chat_id))
    }

    /// The chat that posts a person's stories.
    async fn poster_chat(&self, client_id: i32, who: Who) -> Result<i64, String> {
        match who {
            Who::User(user) => {
                let enums::Chat::Chat(chat) =
                    functions::create_private_chat(user, false, client_id)
                        .await
                        .map_err(public_error)?;
                Ok(chat.id)
            }
            Who::Chat(chat) => Ok(chat),
        }
    }

    /// A chat's public username, for links.
    async fn chat_username(&self, client_id: i32, chat: &types::Chat) -> String {
        let usernames = match &chat.r#type {
            ChatType::Private(private) => {
                match functions::get_user(private.user_id, client_id).await {
                    Ok(enums::User::User(user)) => user.usernames,
                    Err(_) => None,
                }
            }
            ChatType::Supergroup(group) => {
                match functions::get_supergroup(group.supergroup_id, client_id).await {
                    Ok(enums::Supergroup::Supergroup(group)) => group.usernames,
                    Err(_) => None,
                }
            }
            _ => None,
        };
        usernames
            .and_then(|names| names.active_usernames.into_iter().next())
            .unwrap_or_default()
    }

    /// The person a chat is with, or the chat as one (a channel).
    async fn poster(&self, id: &str, client_id: i32, chat_id: i64) -> Result<Person, String> {
        let enums::Chat::Chat(chat) = functions::get_chat(chat_id, client_id)
            .await
            .map_err(public_error)?;
        match &chat.r#type {
            ChatType::Private(private) => {
                self.user_person(id, client_id, private.user_id, false)
                    .await
            }
            _ => {
                let username = self.chat_username(client_id, &chat).await;
                Ok(person_of_chat(id, &chat, username))
            }
        }
    }

    /// People Telegram finds by a number, a name or a username.
    pub async fn find_people(&self, id: &str, query: &str) -> Result<Vec<Person>, String> {
        let client_id = self.ready_client(id)?;
        let query = query.trim().trim_start_matches('@');
        if query.is_empty() {
            return Ok(Vec::new());
        }
        let mut users: Vec<i64> = Vec::new();
        if is_number(query) {
            if let Some(user) = self.number_user(client_id, &digits(query)).await? {
                users.push(user);
            }
        } else {
            let enums::Users::Users(contacts) =
                functions::search_contacts(query.to_owned(), FOUND_LIMIT, client_id)
                    .await
                    .map_err(public_error)?;
            users.extend(contacts.user_ids);
            let enums::Chats::Chats(public) =
                functions::search_public_chats(query.to_owned(), None, client_id)
                    .await
                    .map_err(public_error)?;
            for chat_id in public.chat_ids {
                if let Ok(enums::Chat::Chat(chat)) = functions::get_chat(chat_id, client_id).await {
                    if let ChatType::Private(private) = chat.r#type {
                        users.push(private.user_id);
                    }
                }
            }
        }
        let mut seen = std::collections::HashSet::new();
        users.retain(|user| seen.insert(*user));
        let mut found = Vec::with_capacity(users.len());
        for user in users {
            if let Ok(person) = self.user_person(id, client_id, user, false).await {
                found.push(person);
            }
        }
        Ok(found)
    }

    /// Someone as they are now: `user:<id>`, or `chat:<id>` for a channel
    /// that posts stories.
    pub async fn person(&self, id: &str, user: &str) -> Result<Person, String> {
        let client_id = self.ready_client(id)?;
        match who(user)? {
            Who::User(user) => self.user_person(id, client_id, user, true).await,
            Who::Chat(chat) => self.poster(id, client_id, chat).await,
        }
    }

    /// What this account wrote about someone, for itself; "" for nothing.
    /// TDLib answers with what it kept, however old, and asks Telegram
    /// behind it (`UserManager::load_user_full`): after a start that may be
    /// a note since removed. `updateUserFullInfo` then sets it right.
    pub async fn person_note(&self, id: &str, user: &str) -> Result<String, String> {
        let client_id = self.ready_client(id)?;
        let user = noted(user)?;
        self.shared.told.asks_note(client_id, user);
        let enums::UserFullInfo::UserFullInfo(full) =
            functions::get_user_full_info(user, client_id)
                .await
                .map_err(public_error)?;
        let note = full.note.map(|note| note.text).unwrap_or_default();
        Ok(self.shared.told.note_answered(client_id, user, note))
    }

    pub async fn set_person_note(&self, id: &str, user: &str, text: &str) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        let note = types::FormattedText {
            text: text.to_owned(),
            entities: Vec::new(),
        };
        functions::set_user_note(noted(user)?, note, client_id)
            .await
            .map_err(public_error)
    }

    /// Who a private (or secret) chat is with.
    pub async fn person_of_chat(&self, id: &str, chat_id: &str) -> Result<Option<Person>, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = crate::chat_tdlib_id(id, chat_id)?;
        let enums::Chat::Chat(chat) = functions::get_chat(td_chat_id, client_id)
            .await
            .map_err(public_error)?;
        let user = match &chat.r#type {
            ChatType::Private(private) => private.user_id,
            ChatType::Secret(secret) => secret.user_id,
            _ => return Ok(None),
        };
        let mut person = self.user_person(id, client_id, user, true).await?;
        person.chat_id = Some(format!("{id}:{td_chat_id}"));
        Ok(Some(person))
    }

    /// A page of a group's members, as Telegram's apps ask for a
    /// supergroup's (recent ones first); a basic group has them all in one.
    /// Who left or was banned is not a member.
    pub async fn group_members(
        &self,
        id: &str,
        chat_id: &str,
        from: Option<&str>,
    ) -> Result<MemberPage, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = crate::chat_tdlib_id(id, chat_id)?;
        let enums::Chat::Chat(chat) = functions::get_chat(td_chat_id, client_id)
            .await
            .map_err(public_error)?;
        let offset: i32 = from.and_then(|from| from.parse().ok()).unwrap_or(0);
        let (found, more) = match chat.r#type {
            ChatType::BasicGroup(group) => {
                let enums::BasicGroupFullInfo::BasicGroupFullInfo(full) =
                    functions::get_basic_group_full_info(group.basic_group_id, client_id)
                        .await
                        .map_err(public_error)?;
                (full.members, false)
            }
            ChatType::Supergroup(group) if !group.is_channel => {
                let enums::ChatMembers::ChatMembers(page) = functions::get_supergroup_members(
                    group.supergroup_id,
                    None,
                    offset,
                    MEMBER_PAGE,
                    client_id,
                )
                .await
                .map_err(public_error)?;
                let asked = offset.saturating_add(MEMBER_PAGE);
                let more = !page.members.is_empty() && asked < page.total_count;
                (page.members, more)
            }
            _ => return Err("Telegram lists the members of groups only".into()),
        };
        let mut members = Vec::new();
        for member in found {
            let Some(role) = role_of(&member.status) else {
                continue;
            };
            let person = match member.member_id {
                enums::MessageSender::User(user) => {
                    self.user_person(id, client_id, user.user_id, false).await?
                }
                enums::MessageSender::Chat(chat) => {
                    self.poster(id, client_id, chat.chat_id).await?
                }
            };
            members.push(GroupMember { person, role });
        }
        Ok(MemberPage {
            next: more.then(|| offset.saturating_add(MEMBER_PAGE).to_string()),
            ..MemberPage::whole(members)
        })
    }

    /// Adds to the contacts, takes out of them, blocks or unblocks.
    pub async fn relate(
        &self,
        id: &str,
        user: &str,
        action: PersonAction,
    ) -> Result<Person, String> {
        let client_id = self.ready_client(id)?;
        let Who::User(user_id) = who(user)? else {
            return Err("Telegram has nothing to do about a channel here".into());
        };
        let sender = || enums::MessageSender::User(types::MessageSenderUser { user_id });
        match action {
            PersonAction::Add => {
                let enums::User::User(found) = functions::get_user(user_id, client_id)
                    .await
                    .map_err(public_error)?;
                let first_name = Some(found.first_name.clone())
                    .filter(|name| !name.trim().is_empty())
                    .or_else(|| {
                        found
                            .usernames
                            .as_ref()
                            .and_then(|names| names.active_usernames.first().cloned())
                    })
                    .unwrap_or_else(|| "Telegram user".to_owned());
                let contact = types::ImportedContact {
                    phone_number: found.phone_number.clone(),
                    first_name,
                    last_name: found.last_name.clone(),
                    note: media::no_caption(),
                };
                functions::add_contact(user_id, contact, false, client_id)
                    .await
                    .map_err(public_error)?;
            }
            PersonAction::Remove => functions::remove_contacts(vec![user_id], client_id)
                .await
                .map_err(public_error)?,
            PersonAction::Block => functions::set_message_sender_block_list(
                sender(),
                Some(enums::BlockList::Main),
                client_id,
            )
            .await
            .map_err(public_error)?,
            PersonAction::Unblock => {
                functions::set_message_sender_block_list(sender(), None, client_id)
                    .await
                    .map_err(public_error)?
            }
            PersonAction::Cancel
            | PersonAction::Accept
            | PersonAction::Decline
            | PersonAction::Follow
            | PersonAction::Unfollow => {
                return Err("Telegram has no friend requests or following".into())
            }
        }
        self.user_person(id, client_id, user_id, true).await
    }

    /// The private chat with someone; made (in TDLib alone) when there is
    /// none. Sends nothing.
    pub async fn person_chat(&self, id: &str, user: &str) -> Result<ChatPreview, String> {
        let client_id = self.ready_client(id)?;
        let chat_id = self.poster_chat(client_id, who(user)?).await?;
        let enums::Chat::Chat(chat) = functions::get_chat(chat_id, client_id)
            .await
            .map_err(public_error)?;
        Ok(row(
            &self.shared,
            client_id,
            id,
            chat,
            self.me_id(client_id).await,
        ))
    }

    /// The user a number is, asking Telegram once per number: TDLib's own
    /// copy first, then Telegram. A short flood wait is waited out.
    async fn number_user(&self, client_id: i32, number: &str) -> Result<Option<i64>, String> {
        let key = (client_id, number.to_owned());
        if let Some(known) = self.shared.phones.lock().expect("phones").get(&key) {
            return Ok(*known);
        }
        let local =
            functions::search_user_by_phone_number(number.to_owned(), true, client_id).await;
        let found = match local {
            Ok(enums::User::User(user)) => Some(user.id),
            Err(_) => loop {
                match functions::search_user_by_phone_number(number.to_owned(), false, client_id)
                    .await
                {
                    Ok(enums::User::User(user)) => break Some(user.id),
                    Err(error) if error.code == 404 => break None,
                    Err(error) => match crate::backfill::retry_after(&error) {
                        Some(wait) if wait <= LONGEST_WAIT => rt::sleep(wait).await,
                        _ => return Err(public_error(error)),
                    },
                }
            },
        };
        self.shared
            .phones
            .lock()
            .expect("phones")
            .insert(key, found);
        Ok(found)
    }

    /// Which of the person's contacts are on Telegram, by their numbers.
    pub async fn match_contacts(
        &self,
        id: &str,
        contacts: &[Contact],
    ) -> Result<Vec<ContactMatch>, String> {
        let client_id = self.ready_client(id)?;
        let mut matches = Vec::new();
        for contact in contacts {
            for phone in &contact.phones {
                let number = digits(phone);
                if number.len() < 5 {
                    continue;
                }
                if let Some(user) = self.number_user(client_id, &number).await? {
                    let person = self.user_person(id, client_id, user, false).await?;
                    matches.push(ContactMatch {
                        by: phone.clone(),
                        person,
                    });
                    break;
                }
            }
        }
        Ok(matches)
    }

    /// A user's profile photos, newest first; `from` is how many to skip.
    pub async fn profile_photos(
        &self,
        id: &str,
        user: &str,
        from: Option<&str>,
    ) -> Result<PhotoPage, String> {
        let client_id = self.ready_client(id)?;
        match who(user)? {
            Who::User(user) => self.user_photos(client_id, user, from).await,
            Who::Chat(chat) => self.group_photos(client_id, chat, from).await,
        }
    }

    async fn user_photos(
        &self,
        client_id: i32,
        user: i64,
        from: Option<&str>,
    ) -> Result<PhotoPage, String> {
        let offset = from.and_then(|from| from.parse::<i32>().ok()).unwrap_or(0);
        let enums::ChatPhotos::ChatPhotos(found) =
            functions::get_user_profile_photos(user, offset, PHOTO_PAGE, client_id)
                .await
                .map_err(public_error)?;
        let next = offset + found.photos.len() as i32;
        Ok(PhotoPage {
            photos: found
                .photos
                .iter()
                .filter_map(|photo| photo_message(photo, photo.id.to_string()))
                .collect(),
            next: (!found.photos.is_empty() && next < found.total_count).then(|| next.to_string()),
        })
    }

    /// A group's or channel's photos: the current one, then those its
    /// "changed the photo" messages carry; `from` is the message to go on
    /// from. The current one is always named `photo<id>`, never by its
    /// message: deleting that message alone would leave the group its photo.
    async fn group_photos(
        &self,
        client_id: i32,
        chat_id: i64,
        from: Option<&str>,
    ) -> Result<PhotoPage, String> {
        let from_message = from.and_then(|from| from.parse::<i64>().ok()).unwrap_or(0);
        let mut photos = Vec::new();
        let mut ids = std::collections::HashSet::new();
        // Of the first page: whether the chat has a photo now, and the one
        // its full info tells.
        let mut now: Option<Option<types::ChatPhoto>> = None;
        if from_message == 0 {
            let enums::Chat::Chat(chat) = functions::get_chat(chat_id, client_id)
                .await
                .map_err(public_error)?;
            let current = match chat.r#type {
                ChatType::BasicGroup(group) => {
                    match functions::get_basic_group_full_info(group.basic_group_id, client_id)
                        .await
                    {
                        Ok(enums::BasicGroupFullInfo::BasicGroupFullInfo(info)) => info.photo,
                        Err(error) => return Err(public_error(error)),
                    }
                }
                ChatType::Supergroup(group) => {
                    match functions::get_supergroup_full_info(group.supergroup_id, client_id).await
                    {
                        Ok(enums::SupergroupFullInfo::SupergroupFullInfo(info)) => info.photo,
                        Err(error) => return Err(public_error(error)),
                    }
                }
                ChatType::Private(private) => {
                    return self.user_photos(client_id, private.user_id, from).await;
                }
                ChatType::Secret(secret) => {
                    return self.user_photos(client_id, secret.user_id, from).await;
                }
            };
            // The chat itself hears of a photo set or taken away at once;
            // its full info may still have the one before.
            now = chat.photo.is_some().then_some(current);
        }
        let enums::FoundChatMessages::FoundChatMessages(found) = functions::search_chat_messages(
            chat_id,
            None,
            String::new(),
            None,
            from_message,
            0,
            PHOTO_PAGE,
            Some(enums::SearchMessagesFilter::ChatPhoto),
            client_id,
        )
        .await
        .map_err(public_error)?;
        if let Some(told) = now {
            let set = found
                .messages
                .iter()
                .find_map(|message| match &message.content {
                    MessageContent::MessageChatChangePhoto(change) => Some(&change.photo),
                    _ => None,
                });
            if let Some(current) = current_photo(told.as_ref(), set) {
                ids.insert(current.id);
                photos.extend(photo_message(current, format!("photo{}", current.id)));
            }
        }
        for message in &found.messages {
            if let MessageContent::MessageChatChangePhoto(change) = &message.content {
                if ids.insert(change.photo.id) {
                    let mut shown = photo_message(&change.photo, message.id.to_string());
                    if let Some(shown) = &mut shown {
                        shown.date = message.date;
                    }
                    photos.extend(shown);
                }
            }
        }
        Ok(PhotoPage {
            photos,
            next: (found.next_from_message_id != 0).then(|| found.next_from_message_id.to_string()),
        })
    }

    /// A group's or channel's photos (a private chat's are its user's).
    pub async fn chat_photos(
        &self,
        id: &str,
        chat_id: &str,
        from: Option<&str>,
    ) -> Result<PhotoPage, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = crate::chat_tdlib_id(id, chat_id)?;
        self.group_photos(client_id, td_chat_id, from).await
    }

    /// Everyone with active stories in the main story list, the first in
    /// Telegram's order first. Loads the list as Telegram's apps do; tells
    /// nobody anything.
    pub async fn story_authors(&self, id: &str) -> Result<Vec<StoryAuthor>, String> {
        let client_id = self.ready_client(id)?;
        for _ in 0..STORY_PAGES {
            match functions::load_active_stories(enums::StoryList::Main, client_id).await {
                Ok(()) => {}
                // All are loaded.
                Err(error) if error.code == 404 => break,
                Err(error) => return Err(public_error(error)),
            }
        }
        let me = self.me_id(client_id).await;
        let mut lists: Vec<types::ChatActiveStories> = self
            .shared
            .stories
            .lock()
            .expect("stories")
            .get(&client_id)
            .map(|chats| {
                chats
                    .values()
                    .filter(|list| list.chat_id != me)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        lists.sort_by_key(|list| std::cmp::Reverse((list.order, list.chat_id)));
        let mut authors = Vec::with_capacity(lists.len());
        for list in lists {
            let Some((count, newest, seen)) = rings(&list) else {
                continue;
            };
            let Ok(person) = self.poster(id, client_id, list.chat_id).await else {
                continue;
            };
            authors.push(StoryAuthor {
                person,
                count,
                newest,
                // Not in the list: TDLib tells once they are gone.
                until: 0,
                seen,
            });
        }
        Ok(authors)
    }

    /// Someone's active stories, oldest first, unseen.
    pub async fn stories(&self, id: &str, user: &str) -> Result<Vec<Story>, String> {
        let client_id = self.ready_client(id)?;
        let chat_id = self.poster_chat(client_id, who(user)?).await?;
        let enums::ChatActiveStories::ChatActiveStories(active) =
            functions::get_chat_active_stories(chat_id, client_id)
                .await
                .map_err(public_error)?;
        self.shown_stories(
            client_id,
            chat_id,
            active.stories.iter().map(|s| s.story_id),
        )
        .await
    }

    /// The stories `ids` of a chat, as the page shows them.
    async fn shown_stories(
        &self,
        client_id: i32,
        chat_id: i64,
        ids: impl Iterator<Item = i32>,
    ) -> Result<Vec<Story>, String> {
        let me = self.me_id(client_id).await;
        let username = match functions::get_chat(chat_id, client_id).await {
            Ok(enums::Chat::Chat(chat)) => self.chat_username(client_id, &chat).await,
            Err(_) => String::new(),
        };
        let takes = story_reactions(client_id).await;
        let mut stories = Vec::new();
        for story_id in ids {
            // getStory alone: never openStory, which counts a view.
            match functions::get_story(chat_id, story_id, false, client_id).await {
                Ok(enums::Story::Story(story)) => {
                    stories.extend(story_of(&story, me, &username, &takes));
                }
                // Gone since the list came.
                Err(error) if error.code == 404 => {}
                Err(error) => return Err(public_error(error)),
            }
        }
        Ok(stories)
    }

    /// Answers a story with a message in the chat with its poster.
    pub async fn reply_to_story(
        &self,
        id: &str,
        user: &str,
        story: &str,
        text: &str,
    ) -> Result<Message, String> {
        let client_id = self.ready_client(id)?;
        let text = text.trim();
        if text.is_empty() {
            return Err("message is empty".into());
        }
        let story_id = story
            .parse::<i32>()
            .map_err(|_| "story id is not a Telegram id".to_owned())?;
        let chat_id = self.poster_chat(client_id, who(user)?).await?;
        let reply = enums::InputMessageReplyTo::Story(types::InputMessageReplyToStory {
            story_poster_chat_id: chat_id,
            story_id,
        });
        self.send_text(
            id,
            &format!("{id}:{chat_id}"),
            text,
            Some(reply),
            &SendOptions::default(),
        )
        .await
    }

    /// Gives a story an emoji, or takes it back with "".
    pub async fn react_to_story(
        &self,
        id: &str,
        user: &str,
        story: &str,
        emoji: &str,
    ) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        let story_id = story
            .parse::<i32>()
            .map_err(|_| "story id is not a Telegram id".to_owned())?;
        let chat_id = self.poster_chat(client_id, who(user)?).await?;
        functions::set_story_reaction(chat_id, story_id, giving(emoji), true, client_id)
            .await
            .map_err(public_error)
    }

    /// The stories kept on someone's profile, newest first (pinned ones
    /// first on the first page), each a post; `from` is the story to go on
    /// from.
    pub async fn posts(
        &self,
        id: &str,
        user: &str,
        from: Option<&str>,
    ) -> Result<PostPage, String> {
        let client_id = self.ready_client(id)?;
        let chat_id = self.poster_chat(client_id, who(user)?).await?;
        let from_story = from.and_then(|from| from.parse::<i32>().ok()).unwrap_or(0);
        let enums::Stories::Stories(found) = functions::get_chat_posted_to_chat_page_stories(
            chat_id, from_story, POST_PAGE, client_id,
        )
        .await
        .map_err(public_error)?;
        let me = self.me_id(client_id).await;
        let username = match functions::get_chat(chat_id, client_id).await {
            Ok(enums::Chat::Chat(chat)) => self.chat_username(client_id, &chat).await,
            Err(_) => String::new(),
        };
        // The next page goes on from the last one here: pinned ones come
        // first, the rest newest first.
        let next = found.stories.last().map(|story| story.id.to_string());
        Ok(PostPage {
            posts: found
                .stories
                .iter()
                .filter_map(|story| story_of(story, me, &username, &[]))
                .map(|story| Post {
                    messages: vec![story.message],
                    link: story.link,
                })
                .collect(),
            next,
        })
    }
}

/// The reactions Telegram offers for a story; a few it always has when it
/// does not say.
async fn story_reactions(client_id: i32) -> Vec<String> {
    let found = functions::get_story_available_reactions(STORY_REACTION_ROW, client_id).await;
    let found = found.map_or_else(
        |_| Vec::new(),
        |enums::AvailableReactions::AvailableReactions(found)| offered(&found),
    );
    if found.is_empty() {
        ["❤", "🔥", "👍", "🤣"].map(str::to_owned).to_vec()
    } else {
        found
    }
}

/// How many reactions Telegram is asked for in a row (5 to 25).
const STORY_REACTION_ROW: i32 = 8;

/// What a story is given for an emoji of the page's; none takes the
/// reaction back.
fn giving(emoji: &str) -> Option<enums::ReactionType> {
    (!emoji.is_empty()).then(|| {
        enums::ReactionType::Emoji(types::ReactionTypeEmoji {
            emoji: reaction_emoji(emoji),
        })
    })
}

/// The photo a chat that has one shows now: what its full info told, or
/// what its newest "changed the photo" message set, whichever is newer. The
/// full info comes later than the message; the message may be deleted.
fn current_photo<'a>(
    told: Option<&'a types::ChatPhoto>,
    set: Option<&'a types::ChatPhoto>,
) -> Option<&'a types::ChatPhoto> {
    match (told, set) {
        (Some(told), Some(set)) if set.added_date >= told.added_date => Some(set),
        (told, set) => told.or(set),
    }
}

/// Test hooks for the live check (`integration/networks/examples/people_live.rs`):
/// a story only one person may see, who saw it, and taking it down.
#[cfg(all(feature = "testing", not(target_os = "emscripten")))]
impl Client {
    /// Posts `photo` as a story that only `viewer` (a user id) may see, for
    /// a day (the only period without Premium; `keep`: on the profile too, as
    /// a post), and returns its id once
    /// Telegram has it (`postStory` answers with a temporary one).
    pub async fn post_test_story(
        &self,
        id: &str,
        photo: &std::path::Path,
        viewer: i64,
        keep: bool,
    ) -> Result<i32, String> {
        let client_id = self.ready_client(id)?;
        let (me, _) = self.me(id).await?;
        let chat_id = self.poster_chat(client_id, Who::User(me)).await?;
        match functions::can_post_story(chat_id, client_id)
            .await
            .map_err(public_error)?
        {
            enums::CanPostStoryResult::Ok(_) => {}
            other => return Err(format!("cannot post a story: {other:?}")),
        }
        let before = self.own_story_ids(client_id, chat_id).await?;
        let content = enums::InputStoryContent::Photo(types::InputStoryContentPhoto {
            photo: enums::InputFile::Local(types::InputFileLocal {
                path: photo.display().to_string(),
            }),
            added_sticker_file_ids: Vec::new(),
        });
        let privacy =
            enums::StoryPrivacySettings::SelectedUsers(types::StoryPrivacySettingsSelectedUsers {
                user_ids: vec![viewer],
            });
        let enums::Story::Story(story) = functions::post_story(
            chat_id,
            content,
            None,
            None,
            None,
            privacy,
            Vec::new(),
            86_400,
            None,
            keep,
            true,
            client_id,
        )
        .await
        .map_err(public_error)?;
        for _ in 0..60 {
            let now = self.own_story_ids(client_id, chat_id).await?;
            let new = now
                .into_iter()
                .filter(|id| *id != story.id && !before.contains(id));
            if let Some(id) = new.max() {
                return Ok(id);
            }
            rt::sleep(Duration::from_secs(1)).await;
        }
        Err(format!("story {} never reached Telegram", story.id))
    }

    /// The reactions Telegram offers this account for a story, as the page
    /// gets them.
    pub async fn test_story_reactions(&self, id: &str) -> Result<Vec<String>, String> {
        Ok(story_reactions(self.ready_client(id)?).await)
    }

    /// The account's own story that is up now, the newest one.
    pub async fn test_story_up(&self, id: &str) -> Result<Option<i32>, String> {
        let client_id = self.ready_client(id)?;
        let (me, _) = self.me(id).await?;
        let chat_id = self.poster_chat(client_id, Who::User(me)).await?;
        let up = self.own_story_ids(client_id, chat_id).await?;
        Ok(up.into_iter().max())
    }

    async fn own_story_ids(&self, client_id: i32, chat_id: i64) -> Result<Vec<i32>, String> {
        let enums::ChatActiveStories::ChatActiveStories(active) =
            functions::get_chat_active_stories(chat_id, client_id)
                .await
                .map_err(public_error)?;
        Ok(active.stories.iter().map(|story| story.story_id).collect())
    }

    /// How many have seen one of the account's own stories.
    pub async fn test_story_viewers(&self, id: &str, story: i32) -> Result<i32, String> {
        let client_id = self.ready_client(id)?;
        let enums::StoryInteractions::StoryInteractions(found) = functions::get_story_interactions(
            story,
            String::new(),
            false,
            false,
            false,
            String::new(),
            50,
            client_id,
        )
        .await
        .map_err(public_error)?;
        Ok(found.total_count)
    }

    /// The emoji `user` gave one of the account's own stories.
    pub async fn test_story_reaction(
        &self,
        id: &str,
        story: i32,
        user: i64,
    ) -> Result<Option<String>, String> {
        let client_id = self.ready_client(id)?;
        let enums::StoryInteractions::StoryInteractions(found) = functions::get_story_interactions(
            story,
            String::new(),
            false,
            false,
            false,
            String::new(),
            50,
            client_id,
        )
        .await
        .map_err(public_error)?;
        Ok(found.interactions.into_iter().find_map(|one| {
            let from = matches!(
                &one.actor_id,
                enums::MessageSender::User(who) if who.user_id == user
            );
            match one.r#type {
                enums::StoryInteractionType::View(view) if from => {
                    match view.chosen_reaction_type {
                        Some(enums::ReactionType::Emoji(emoji)) => Some(emoji.emoji),
                        _ => None,
                    }
                }
                _ => None,
            }
        }))
    }

    /// Takes one of the account's own stories down.
    pub async fn delete_test_story(&self, id: &str, story: i32) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        let (me, _) = self.me(id).await?;
        let chat_id = self.poster_chat(client_id, Who::User(me)).await?;
        functions::delete_story(chat_id, story, client_id)
            .await
            .map_err(public_error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(id: i64, first: &str, username: &str, contact: bool) -> types::User {
        types::User {
            id,
            first_name: first.into(),
            last_name: String::new(),
            usernames: (!username.is_empty()).then(|| types::Usernames {
                active_usernames: vec![username.into()],
                ..types::Usernames::default()
            }),
            phone_number: "15550001111".into(),
            status: enums::UserStatus::Empty,
            profile_photo: None,
            accent_color_id: 0,
            background_custom_emoji_id: 0,
            upgraded_gift_colors: None,
            profile_accent_color_id: -1,
            profile_background_custom_emoji_id: 0,
            emoji_status: None,
            is_contact: contact,
            is_mutual_contact: false,
            is_close_friend: false,
            verification_status: None,
            is_premium: false,
            is_support: false,
            restriction_info: None,
            active_story_state: None,
            restricts_new_chats: false,
            paid_message_star_count: 0,
            have_access: true,
            r#type: enums::UserType::Regular,
            language_code: String::new(),
            added_to_attachment_menu: false,
        }
    }

    #[test]
    fn a_groups_current_photo_is_the_newer_of_what_is_told_and_set() {
        let photo = |id, added_date| types::ChatPhoto {
            id,
            added_date,
            minithumbnail: None,
            sizes: Vec::new(),
            animation: None,
            small_animation: None,
            sticker: None,
        };
        let id = |told, set| current_photo(told, set).map(|photo| photo.id);
        let (old, new) = (photo(1, 100), photo(2, 200));
        assert_eq!(id(None, Some(&new)), Some(2));
        assert_eq!(id(Some(&old), Some(&new)), Some(2));
        assert_eq!(id(Some(&new), Some(&old)), Some(2));
        assert_eq!(id(Some(&old), None), Some(1));
        assert_eq!(id(None, None), None);
    }

    #[test]
    fn a_user_is_a_person_with_what_can_be_done_about_them() {
        let stranger = person_of(&user(7, "Ann", "ann_test", false), 1, None, None);
        assert_eq!(stranger.user, "user:7");
        assert_eq!(stranger.username, "ann_test");
        assert_eq!(stranger.link, "https://t.me/ann_test");
        assert_eq!(stranger.phones, vec!["+15550001111".to_owned()]);
        assert_eq!(stranger.relation, Relation::None);
        assert_eq!(
            stranger.actions,
            vec![PersonAction::Add, PersonAction::Block]
        );

        let contact = person_of(&user(7, "Ann", "", true), 1, None, Some("a:7".into()));
        assert_eq!(contact.relation, Relation::Friend);
        assert_eq!(
            contact.actions,
            vec![PersonAction::Remove, PersonAction::Block]
        );
        assert_eq!(contact.chat_id.as_deref(), Some("a:7"));
        assert!(contact.link.is_empty());

        let me = person_of(&user(1, "Me", "", false), 1, None, None);
        assert_eq!(me.relation, Relation::Me);
        assert!(me.actions.is_empty());
    }

    #[test]
    fn full_info_says_blocked_and_the_bio() {
        let full = Full {
            blocked: true,
            bio: "Made-up bio".into(),
        };
        let blocked = person_of(&user(7, "Ann", "", true), 1, Some(&full), None);
        assert_eq!(blocked.relation, Relation::Blocked);
        assert_eq!(blocked.actions, vec![PersonAction::Unblock]);
        assert_eq!(blocked.bio, "Made-up bio");
    }

    #[test]
    fn a_bot_is_only_blocked_and_a_deleted_account_nothing() {
        let mut bot = user(9, "Bot", "made_up_bot", false);
        bot.r#type = enums::UserType::Bot(types::UserTypeBot::default());
        assert_eq!(
            person_of(&bot, 1, None, None).actions,
            vec![PersonAction::Block]
        );
        let mut gone = user(9, "", "", false);
        gone.r#type = enums::UserType::Deleted;
        assert!(person_of(&gone, 1, None, None).actions.is_empty());
    }

    #[test]
    fn people_ids() {
        assert_eq!(who("user:42"), Ok(Who::User(42)));
        assert_eq!(who("chat:-1001"), Ok(Who::Chat(-1001)));
        assert_eq!(who("42"), Ok(Who::User(42)));
        assert!(who("nobody").is_err());
    }

    #[test]
    fn numbers_and_names() {
        assert!(is_number("+1 555 000-1111"));
        assert!(is_number("15550001111"));
        assert!(!is_number("ann_test"));
        assert!(!is_number("12345"));
        assert!(!is_number("Agent 0071234"));
    }

    fn file(id: i32) -> types::File {
        types::File {
            id,
            ..types::File::default()
        }
    }

    fn size(id: i32, side: i32) -> types::PhotoSize {
        types::PhotoSize {
            photo: file(id),
            width: side,
            height: side,
            ..types::PhotoSize::default()
        }
    }

    fn story(content: enums::StoryContent) -> types::Story {
        types::Story {
            id: 5,
            poster_chat_id: 7,
            poster_id: None,
            date: 1_700_000_000,
            is_being_posted: false,
            is_being_edited: false,
            is_edited: false,
            is_posted_to_chat_page: false,
            is_visible_only_for_self: false,
            can_be_added_to_album: false,
            can_be_deleted: false,
            can_be_edited: false,
            can_be_forwarded: true,
            can_be_replied: true,
            can_set_privacy_settings: false,
            can_toggle_is_posted_to_chat_page: false,
            can_get_statistics: false,
            can_get_interactions: false,
            has_expired_viewers: false,
            repost_info: None,
            interaction_info: None,
            chosen_reaction_type: None,
            privacy_settings: enums::StoryPrivacySettings::CloseFriends,
            content,
            areas: Vec::new(),
            caption: types::FormattedText {
                text: "Made-up caption".into(),
                ..types::FormattedText::default()
            },
            music: None,
            album_ids: Vec::new(),
        }
    }

    #[test]
    fn a_photo_story_is_its_largest_size_with_its_words() {
        let photo = enums::StoryContent::Photo(types::StoryContentPhoto {
            photo: types::Photo {
                sizes: vec![size(1, 90), size(2, 1280)],
                ..types::Photo::default()
            },
        });
        let shown = story_of(&story(photo), 1, "ann_test", &[]).unwrap();
        let media = shown.message.media.as_ref().unwrap();
        assert_eq!((media.file_id, media.thumb_file_id), (2, Some(1)));
        assert_eq!(shown.message.id, "5");
        assert_eq!(shown.message.text, "Made-up caption");
        assert!(shown.can_reply && shown.can_react && !shown.message.outgoing);
        assert_eq!(shown.link, "https://t.me/ann_test/s/5");
        assert_eq!(shown.until, 0);
    }

    #[test]
    fn a_story_shows_the_reaction_this_account_gave_it() {
        let photo = || {
            enums::StoryContent::Photo(types::StoryContentPhoto {
                photo: types::Photo {
                    sizes: vec![size(1, 90)],
                    ..types::Photo::default()
                },
            })
        };
        let shown = |reaction| {
            let given = types::Story {
                chosen_reaction_type: reaction,
                ..story(photo())
            };
            story_of(&given, 1, "", &["❤".to_owned(), "🔥".to_owned()]).unwrap()
        };
        assert!(shown(None).message.reactions.is_empty());
        // As the page sends it, and as Telegram answers it.
        let heart = shown(giving("❤️"));
        assert_eq!(heart.reactions, ["❤", "🔥"]);
        assert_eq!(
            heart.message.reactions,
            [Reaction {
                emoji: "❤".into(),
                count: 1,
                chosen: true,
                custom: None,
            }]
        );
        let custom = enums::ReactionType::CustomEmoji(types::ReactionTypeCustomEmoji {
            custom_emoji_id: 77,
        });
        let own = &shown(Some(custom)).message.reactions[0];
        assert_eq!(
            (own.emoji.as_str(), own.custom.as_deref()),
            ("", Some("77"))
        );
    }

    #[test]
    fn a_story_is_given_an_emoji_as_telegram_spells_it() {
        let emoji = |given: &str| match giving(given) {
            Some(enums::ReactionType::Emoji(emoji)) => Some(emoji.emoji),
            _ => None,
        };
        assert_eq!(emoji("❤️").as_deref(), Some("❤"));
        assert_eq!(emoji("🔥").as_deref(), Some("🔥"));
        assert_eq!(emoji(""), None);
    }

    #[test]
    fn a_video_story_is_a_video_and_a_live_one_is_left_out() {
        let video = enums::StoryContent::Video(types::StoryContentVideo {
            video: types::StoryVideo {
                duration: 4.2,
                width: 720,
                height: 1280,
                has_stickers: false,
                is_animation: false,
                minithumbnail: None,
                thumbnail: None,
                preload_prefix_size: 0,
                cover_frame_timestamp: 0.0,
                video: file(3),
            },
            alternative_video: None,
        });
        let shown = story_of(&story(video), 1, "", &[]).unwrap();
        let media = shown.message.media.unwrap();
        assert_eq!(media.kind, crm_chat_core::MediaKind::Video);
        assert_eq!((media.file_id, media.duration), (3, 5));
        assert!(shown.link.is_empty());
        let live = enums::StoryContent::Live(types::StoryContentLive::default());
        assert!(story_of(&story(live), 1, "", &[]).is_none());
    }

    #[test]
    fn ones_own_story_is_not_answered() {
        let photo = enums::StoryContent::Photo(types::StoryContentPhoto {
            photo: types::Photo {
                sizes: vec![size(2, 1280)],
                ..types::Photo::default()
            },
        });
        let own = story_of(&story(photo), 7, "", &[]).unwrap();
        assert!(own.message.outgoing && !own.can_reply && !own.can_react);
    }

    #[test]
    fn a_moving_profile_photo_is_its_video() {
        let photo = types::ChatPhoto {
            id: 11,
            added_date: 1_600_000_000,
            sizes: vec![size(1, 160), size(2, 640)],
            animation: Some(types::AnimatedChatPhoto {
                length: 800,
                file: file(4),
                main_frame_timestamp: 0.0,
            }),
            minithumbnail: None,
            small_animation: None,
            sticker: None,
        };
        let shown = photo_message(&photo, "11".into()).unwrap();
        let media = shown.media.unwrap();
        assert_eq!(media.kind, crm_chat_core::MediaKind::Video);
        assert_eq!((media.file_id, media.thumb_file_id), (4, Some(2)));
        assert_eq!(shown.date, 1_600_000_000);
        let still = types::ChatPhoto {
            animation: None,
            ..photo
        };
        let media = photo_message(&still, "11".into()).unwrap().media.unwrap();
        assert_eq!(
            (media.kind, media.file_id),
            (crm_chat_core::MediaKind::Photo, 2)
        );
    }

    #[test]
    fn active_stories_are_kept_until_they_are_gone() {
        let shared = Shared::new();
        let list = types::ChatActiveStories {
            chat_id: 7,
            list: Some(enums::StoryList::Main),
            stories: vec![types::StoryInfo {
                story_id: 5,
                date: 1,
                ..types::StoryInfo::default()
            }],
            ..types::ChatActiveStories::default()
        };
        assert_eq!(rings(&list), Some((1, 1, 0)));
        let seen = types::ChatActiveStories {
            max_read_story_id: 5,
            ..list.clone()
        };
        assert_eq!(rings(&seen), Some((1, 1, 1)));
        let hidden = types::ChatActiveStories {
            list: Some(enums::StoryList::Archive),
            ..list.clone()
        };
        assert_eq!(rings(&hidden), None);
        record(&shared, 3, list.clone());
        assert!(shared.stories.lock().unwrap()[&3].contains_key(&7));
        record(
            &shared,
            3,
            types::ChatActiveStories {
                stories: Vec::new(),
                ..list
            },
        );
        assert!(!shared.stories.lock().unwrap()[&3].contains_key(&7));
    }
}
