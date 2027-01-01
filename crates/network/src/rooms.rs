//! Looking after groups, channels, folders and people: who is in a chat,
//! its name and links, its history, the folders chats are sorted into, and
//! what a profile says beside its name.
//!
//! People are named by the network's user id as a string, with or without
//! the page's `user:` before it ([`user_id`]).

use async_trait::async_trait;
use crm_chat_core::{
    ClearRule, EditRule, FolderRules, InviteLink, JoinAsk, LinkRules, MemberFilter, NamedChats,
    Role, Roster,
};

use crate::{MaybeSendSync, Result};

/// The network's id of a person the page names `user:7` or `7`.
pub fn user_id(user: &str) -> &str {
    user.strip_prefix("user:").unwrap_or(user)
}

/// A group's or channel's people for those who look after it (`members`):
/// by name, by what they may do, the banned ones too. The plain list any
/// network can tell is [`GroupMembers`](crate::GroupMembers). Adding someone is
/// [`Joining::add_member`](crate::Joining::add_member), changing what they
/// are is [`Moderation`](crate::Moderation).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait Members: MaybeSendSync {
    /// Those whose names match `query` ("" for all), admins first where the
    /// network orders them so. `next` is the page before's.
    async fn members(
        &self,
        id: &str,
        chat_id: &str,
        filter: MemberFilter,
        query: &str,
        next: Option<&str>,
    ) -> Result<Roster>;

    /// What this account is in the chat: which of the changes to offer.
    async fn own_role(&self, id: &str, chat_id: &str) -> Result<Role>;
}

/// Changing what a group or channel is called (`editChat`). The other
/// parts are [`Profiles::set_description`](crate::Profiles::set_description),
/// [`Joining::set_public_name`](crate::Joining::set_public_name) and
/// [`OwnPhotos`](crate::OwnPhotos); [`edit_rule`](Self::edit_rule) says
/// which of them this account may change.
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait EditChat: MaybeSendSync {
    async fn edit_rule(&self, id: &str, chat_id: &str) -> Result<EditRule>;

    async fn set_title(&self, id: &str, chat_id: &str, title: &str) -> Result<()>;
}

/// The links that let people into a chat, and those who ask to come in
/// (`inviteLinks`).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait InviteLinks: MaybeSendSync {
    /// The account's links to the chat, the lasting one first, ended ones
    /// last.
    async fn invite_links(&self, id: &str, chat_id: &str) -> Result<Vec<InviteLink>>;

    /// Whether a chat has several links, each with a name, an end and a
    /// limit of its own (`manyLinks`). Otherwise it has one, and whether an
    /// admin lets each one in is all there is to change of it. By default
    /// it has.
    fn many_links(&self) -> bool {
        true
    }

    /// Whether such a link can have a name and let in only those an admin
    /// accepts, and is changed after it was made (`changeLinks`). Otherwise
    /// another is made in its place, and [`change_link`](Self::change_link),
    /// [`join_asks`](Self::join_asks) and [`answer_ask`](Self::answer_ask)
    /// have nothing to do. By default it can.
    fn changes_links(&self) -> bool {
        true
    }

    async fn make_link(&self, id: &str, chat_id: &str, rules: &LinkRules) -> Result<InviteLink>;

    async fn change_link(
        &self,
        id: &str,
        chat_id: &str,
        link: &str,
        rules: &LinkRules,
    ) -> Result<InviteLink>;

    /// Nobody comes in by it any more. Ending the lasting link makes
    /// another.
    async fn end_link(&self, id: &str, chat_id: &str, link: &str) -> Result<()>;

    async fn join_asks(&self, id: &str, chat_id: &str) -> Result<Vec<JoinAsk>>;

    /// Lets someone in, or turns them down.
    async fn answer_ask(&self, id: &str, chat_id: &str, user: &str, accept: bool) -> Result<()>;
}

/// Emptying a chat that stays in the list (`clearHistory`).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait ClearHistory: MaybeSendSync {
    async fn clear_rule(&self, id: &str, chat_id: &str) -> Result<ClearRule>;

    /// Whether some chats can be emptied for everyone in them
    /// (`clearForAll`); [`clear_rule`](Self::clear_rule) says which.
    fn for_everyone(&self) -> bool {
        true
    }

    /// Deletes what was written from `from` to `to` (Unix seconds, both in
    /// it); 0 and 0 is all of it. It cannot be taken back.
    async fn clear_history(
        &self,
        id: &str,
        chat_id: &str,
        from: i64,
        to: i64,
        everyone: bool,
    ) -> Result<()>;
}

/// Making and changing the account's folders (`editFolders`), which
/// `LiveEvent::Folders` lists and tells the changes of.
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait EditFolders: MaybeSendSync {
    async fn folder_rules(&self, id: &str, folder: i32) -> Result<FolderRules>;

    /// Whether a folder can take whole kinds of chat, and leave some out of
    /// them (`folderKinds`). Otherwise it has the chats chosen for it. By
    /// default it can.
    fn takes_kinds(&self) -> bool {
        true
    }

    /// Whether [`folder_link`](Self::folder_link) works (`shareFolders`).
    /// By default it does.
    fn shares(&self) -> bool {
        true
    }

    /// Changes `folder`, or makes one for `None`; answers its id.
    async fn save_folder(&self, id: &str, folder: Option<i32>, rules: &FolderRules) -> Result<i32>;

    /// The chats in it stay.
    async fn delete_folder(&self, id: &str, folder: i32) -> Result<()>;

    /// All the folders, in their new order.
    async fn order_folders(&self, id: &str, folders: &[i32]) -> Result<()>;

    /// A link that gives others the folder with its chats.
    async fn folder_link(&self, id: &str, folder: i32) -> Result<String> {
        let _ = (id, folder);
        Err(crate::Error::unsupported("folderLink"))
    }
}

/// What a profile leads to (`related`): the groups both are in, and
/// channels like this one. A profile's birthday comes with `ChatProfile`.
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait Related: MaybeSendSync {
    async fn common_groups(
        &self,
        id: &str,
        chat_id: &str,
        next: Option<&str>,
    ) -> Result<NamedChats>;

    /// By default none.
    async fn similar_channels(&self, id: &str, chat_id: &str) -> Result<NamedChats> {
        let _ = (id, chat_id);
        Ok(NamedChats::default())
    }
}
