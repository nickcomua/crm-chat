//! People on a network: finding them, what this account is to them, which
//! of the person's contacts they are, their photos, stories and posts.
//!
//! A story and a post carry a [`Message`], so that the page shows, saves
//! and shares their media as it does a message's.

use serde::{Deserialize, Serialize};

use crate::{Message, Sender, Upload};

/// Someone on a network.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Person {
    /// The network's id of them, for this network's calls alone.
    pub user: String,
    pub name: String,
    /// Without an `@`; "" where the network has none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub username: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub phones: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub emails: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub bio: String,
    /// The small photo's file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub photo: Option<i32>,
    /// A tiny inline JPEG (base64), shown until the photo loads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mini: Option<String>,
    /// Their page on the network's site.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub link: String,
    pub relation: Relation,
    /// What this account may do now, the first one foremost.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<PersonAction>,
    /// Their private chat in the chat list, when there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat_id: Option<String>,
    /// Their stories, posts or friends are for those they let in only.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub private: bool,
}

/// What this account is to someone.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Relation {
    #[default]
    None,
    /// This account itself.
    Me,
    /// A contact, friend or connection.
    Friend,
    /// This account follows them.
    Following,
    /// This account asked to be a friend or to follow.
    Asked,
    /// They asked this account.
    Asks,
    Blocked,
}

/// What this account can do about someone. The page names each and shows
/// those in [`Person::actions`], whatever the network.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PersonAction {
    /// Ask to be friends, or add to the contacts where nobody is asked.
    Add,
    /// Take the request back.
    Cancel,
    Accept,
    Decline,
    /// No longer friends, or out of the contacts.
    Remove,
    Follow,
    Unfollow,
    Block,
    Unblock,
}

/// One of the person's contacts found on a network.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContactMatch {
    /// The phone number or email as it was asked about.
    pub by: String,
    pub person: Person,
}

/// What someone is in a group, above an ordinary member.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MemberRole {
    #[default]
    Member,
    Admin,
    /// Who made the group, or has it now.
    Owner,
}

impl MemberRole {
    fn is_member(&self) -> bool {
        *self == Self::Member
    }
}

/// Someone in a group.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupMember {
    #[serde(flatten)]
    pub person: Person,
    #[serde(default, skip_serializing_if = "MemberRole::is_member")]
    pub role: MemberRole,
}

/// The people in a group: its owner and admins first, then in the
/// network's own order.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemberPage {
    pub members: Vec<GroupMember>,
    /// Where the next page starts; none after the last.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

impl MemberPage {
    /// Everyone at once, for a network that has its groups' members whole.
    pub fn whole(mut members: Vec<GroupMember>) -> Self {
        members.sort_by_key(|member| std::cmp::Reverse(member.role as u8));
        Self {
            members,
            next: None,
        }
    }
}

/// Someone's profile photos, newest first.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhotoPage {
    /// Each a message with one photo or video.
    pub photos: Vec<Message>,
    /// Where the next page starts; none after the last.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

/// Someone who has stories now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoryAuthor {
    pub person: Person,
    /// How many there are; 0 when the network does not say.
    pub count: i32,
    /// When the newest was posted (Unix seconds).
    pub newest: i32,
    /// When the last of them goes; 0 when the network does not say, and then
    /// tells once it is gone (`LiveEvent::Stories`).
    pub until: i32,
    /// When the newest the account saw on another device was posted; 0 for
    /// none, or when the network does not say.
    pub seen: i32,
}

/// A story. Loading or showing one tells its author nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Story {
    /// The media and words; its id is the story's.
    pub message: Message,
    /// When it goes (Unix seconds); 0 when it stays.
    pub until: i32,
    /// A text answer goes to the author's chat, which shows them that this
    /// account saw it.
    pub can_reply: bool,
    pub can_react: bool,
    /// The only emoji it takes; empty where the network takes the usual
    /// ones.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub reactions: Vec<String>,
    /// This account's own, which it can take down from here.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub can_delete: bool,
    /// Its page on the network's site.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub link: String,
}

/// Who a story of one's own can go to.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoryAudience {
    pub choices: Vec<AudienceChoice>,
    /// The choice in force on the account; "" when the network does not
    /// say. Then the person picks one: "everyone" is never guessed.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub chosen: String,
    /// Who can be picked, for a choice that takes people.
    pub people: Vec<Sender>,
}

/// One answer to "who sees it".
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudienceChoice {
    pub id: String,
    /// In words, as the page shows it.
    pub label: String,
    /// It goes to the people picked with it ([`NewStory::people`]).
    pub picks: bool,
}

/// A story to put up: words, or a photo or video with words under it.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct NewStory {
    pub text: String,
    /// The photo or video; its own caption is not used.
    pub upload: Option<Upload>,
    /// The [`AudienceChoice::id`] picked.
    pub audience: String,
    /// The people picked, by [`Sender::id`].
    pub people: Vec<String>,
}

/// A post on someone's profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Post {
    /// Its words and media, one message for each photo or video of an
    /// album (the words are with the first); all carry the post's id as
    /// [`Message::album`] when there are several.
    pub messages: Vec<Message>,
    /// Its page on the network's site: what is sent when it is shared.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub link: String,
}

/// Someone's posts, newest first.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PostPage {
    pub posts: Vec<Post>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}
