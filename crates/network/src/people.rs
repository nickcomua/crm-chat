//! People: finding and befriending them, a chat with anyone, the person's
//! contacts on a network, profile photos (theirs and this account's own),
//! this account's own bio, stories and posts
//! (`docs/plans/people.md`). Shared by every network as the other
//! capabilities are.
//!
//! Every call here is one tap of the person's: a network loads nothing of
//! this by itself, keeps to what one of its own clients would ask at that
//! tap, and says a refusal or a wait in words.

use async_trait::async_trait;
use crm_chat_core::{
    BioText, ChatPreview, Contact, ContactMatch, MemberPage, Message, NewStory, Person,
    PersonAction, PhotoPage, PostPage, ReadBy, Story, StoryAudience, StoryAuthor, Upload,
};

use crate::{MaybeSendSync, Result};

/// Finding people on the network, what this account is to them, and a chat
/// with one (`people`).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait People: MaybeSendSync {
    /// People the network finds by a name, username, number or address; the
    /// best first. Not this device's own chats: `search_chats` has those.
    async fn find_people(&self, id: &str, query: &str) -> Result<Vec<Person>>;

    /// Someone as they are now, by [`Person::user`].
    async fn person(&self, id: &str, user: &str) -> Result<Person>;

    /// Who a private chat is with; `None` for any other chat.
    async fn person_of_chat(&self, id: &str, chat_id: &str) -> Result<Option<Person>>;

    /// Does one of [`Person::actions`]; answers them as they are then.
    /// `note` goes with a request where the network takes one.
    async fn relate(
        &self,
        id: &str,
        user: &str,
        action: PersonAction,
        note: &str,
    ) -> Result<Person>;

    /// Whether [`relate`](Self::relate) can block someone and unblock them.
    fn blocks(&self) -> bool {
        true
    }

    /// Those who asked this account to be friends or to follow it, and
    /// those it asked: `Asks` and `Asked`.
    async fn people_asking(&self, id: &str) -> Result<Vec<Person>>;

    /// The private chat with someone, made when there is none. Says nothing
    /// to them: where a chat begins with its first message, the row is this
    /// device's until then.
    async fn person_chat(&self, id: &str, user: &str) -> Result<ChatPreview>;
}

/// Which of the person's contacts are on the network (`matchContacts`).
/// Hands their numbers or addresses to the network, so the page asks only
/// where the person switched it on.
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait MatchContacts: MaybeSendSync {
    /// Asks as few times as the network allows; those not found are left
    /// out.
    async fn match_contacts(&self, id: &str, contacts: &[Contact]) -> Result<Vec<ContactMatch>>;
}

/// The contacts of the phone an account is on (`phoneBook`), which the
/// person may take into the app's own. They come from the phone to this
/// device; nothing is asked of anyone else. `LiveEvent::Contacts` says that
/// they changed.
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait PhoneBook: MaybeSendSync {
    /// One for each number; `person.phones` has all of the contact's, and
    /// `relation` is `Friend`. Those without it are no contacts but people
    /// the account has a chat with, by their number.
    async fn phone_book(&self, id: &str) -> Result<Vec<ContactMatch>>;
}

/// Whom the account writes to most, as the network counts it
/// (`topPeople`).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait TopPeople: MaybeSendSync {
    /// A handful, the most written to first.
    async fn top_people(&self, id: &str) -> Result<Vec<Person>>;
}

/// Someone's profile photos, large (`profilePhotos`).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait ProfilePhotos: MaybeSendSync {
    /// Newest first; only the current one where the network keeps no more.
    async fn profile_photos(&self, id: &str, user: &str, from: Option<&str>) -> Result<PhotoPage>;

    /// A group's or channel's photos.
    async fn chat_photos(&self, id: &str, chat_id: &str, from: Option<&str>) -> Result<PhotoPage>;
}

/// This account's own profile photos, and a group's or channel's where the
/// account may change them (`ownPhotos`). A photo is a photo [`Upload`];
/// `photo` names one of a [`PhotoPage`] by its message id. Each call answers
/// the photos as they are afterwards. What the network or the chat does
/// not allow (no rights in the chat, only one photo kept) answers an error
/// saying so, and changes nothing.
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait OwnPhotos: MaybeSendSync {
    /// Adds a photo to the profile as its current one; where the network
    /// keeps one photo, it replaces it.
    async fn add_own_photo(&self, id: &str, photo: Upload) -> Result<PhotoPage>;

    /// Makes an older photo of the profile its current one again.
    async fn set_own_photo(&self, id: &str, photo: &str) -> Result<PhotoPage>;

    /// Deletes a photo of the profile; the one before it becomes current
    /// where the network keeps more.
    async fn delete_own_photo(&self, id: &str, photo: &str) -> Result<PhotoPage>;

    /// Makes a photo a group's or channel's current one.
    async fn add_chat_photo(&self, id: &str, chat_id: &str, photo: Upload) -> Result<PhotoPage>;

    /// Deletes a group's or channel's photo; the current one leaves the
    /// chat with none, or with the one before it where the network keeps
    /// more.
    async fn delete_chat_photo(&self, id: &str, chat_id: &str, photo: &str) -> Result<PhotoPage>;
}

/// Who is in a group (`groupMembers`), for its profile.
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait GroupMembers: MaybeSendSync {
    /// A page of a group's members, this account among them; `from` is the
    /// page before's [`MemberPage::next`]. An error where the network does
    /// not tell this account (a group whose members are hidden).
    async fn group_members(
        &self,
        id: &str,
        chat_id: &str,
        from: Option<&str>,
    ) -> Result<MemberPage>;
}

/// This account's own bio (`ownBio`): what the network shows under its name,
/// whatever it calls it (about, headline, title). Another person's is
/// [`Person::bio`], and a chat's
/// [`ChatProfile::bio`](crm_chat_core::ChatProfile::bio).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait OwnBio: MaybeSendSync {
    /// The bio, and what the network takes for a new one. It may be a copy
    /// kept on this device, which shows at once and offline;
    /// [`BioText::stored`] says so.
    async fn own_bio(&self, id: &str) -> Result<BioText>;

    /// The bio as the network has it now: waits for the network where
    /// [`own_bio`](Self::own_bio) gives a stored one.
    async fn own_bio_now(&self, id: &str) -> Result<BioText> {
        self.own_bio(id).await
    }

    /// Replaces it, or removes it with ""; answers it as it is then. One
    /// that is too long, or that the network refuses, is an error, and the
    /// old one stays: it is never cut
    /// ([`BioRule::take`](crm_chat_core::BioRule::take)).
    async fn set_own_bio(&self, id: &str, text: &str) -> Result<BioText>;
}

/// Stories (`stories`). Always seen unseen: no call here, nor loading the
/// media, may tell the author that this account looked. A network that
/// cannot show one without telling leaves the story out.
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait Stories: MaybeSendSync {
    /// Everyone this account sees stories of, the newest first.
    async fn story_authors(&self, id: &str) -> Result<Vec<StoryAuthor>>;

    /// Someone's stories, oldest first; none when they have none.
    async fn stories(&self, id: &str, user: &str) -> Result<Vec<Story>>;

    /// Answers a story in the chat with its author; answers the message.
    async fn reply_to_story(
        &self,
        id: &str,
        user: &str,
        story: &str,
        text: &str,
    ) -> Result<Message>;

    /// Gives a story an emoji; "" takes it back. From then on
    /// [`Stories::stories`] answers the story with this account's reaction
    /// chosen among its message's, over restarts too.
    async fn react_to_story(&self, id: &str, user: &str, story: &str, emoji: &str) -> Result<()>;

    /// Whether a reaction can be taken back (`undoStoryReaction`). A
    /// network that cannot refuses "".
    fn undoes_reactions(&self) -> bool {
        true
    }

    /// The network tells of a story as it goes up or is taken down
    /// (`storyNews`), as
    /// [`LiveEvent::Stories`](crm_chat_core::LiveEvent::Stories).
    fn tells_of_stories(&self) -> bool {
        true
    }
}

/// Stories of one's own (`postStories`). The ones up are among
/// [`Stories::story_authors`], under the person whose relation is
/// [`Relation::Me`](crm_chat_core::Relation::Me).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait OwnStories: MaybeSendSync {
    /// Who a story can go to, and what the account has chosen.
    async fn story_audience(&self, id: &str) -> Result<StoryAudience>;

    /// Puts a story up; answers it. One with no words and no file, or for
    /// nobody, is an error.
    async fn post_story(&self, id: &str, story: NewStory) -> Result<Story>;

    /// Takes one down, for everyone.
    async fn delete_story(&self, id: &str, story: &str) -> Result<()>;

    /// Who saw one, as far as the network says.
    async fn story_viewers(&self, id: &str, story: &str) -> Result<ReadBy>;
}

/// The posts on someone's profile (`posts`).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait Posts: MaybeSendSync {
    async fn posts(&self, id: &str, user: &str, from: Option<&str>) -> Result<PostPage>;
}
