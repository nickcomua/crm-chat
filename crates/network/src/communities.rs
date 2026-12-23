//! Groups kept together in a community.

use async_trait::async_trait;
use crm_chat_core::{ChatPreview, CommunityPlace, Joined};

use crate::{MaybeSendSync, Result};

/// The community a group is in (`communities`). Each call names it by one
/// of its groups, as the page opens it from there.
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait Communities: MaybeSendSync {
    /// The group's community with its groups; or, for a group in none, what
    /// this account may do about that.
    async fn community_of(&self, id: &str, chat_id: &str) -> Result<CommunityPlace>;

    /// Makes a community and puts the group into it.
    async fn make_community(
        &self,
        id: &str,
        chat_id: &str,
        title: &str,
        description: &str,
    ) -> Result<()>;

    /// `community` is an id of [`CommunityPlace::own`].
    async fn put_in_community(&self, id: &str, chat_id: &str, community: &str) -> Result<()>;

    /// The group goes on by itself.
    async fn take_out_of_community(&self, id: &str, chat_id: &str) -> Result<()>;

    /// Makes another group in the community of `chat_id`.
    async fn make_community_group(
        &self,
        id: &str,
        chat_id: &str,
        title: &str,
    ) -> Result<ChatPreview>;

    /// Joins `group`, the id of one of the groups the community of `chat_id`
    /// lists.
    async fn join_community_group(&self, id: &str, chat_id: &str, group: &str) -> Result<Joined>;

    /// Ends the community of `chat_id`. Its groups stay, but for the one for
    /// announcements.
    async fn end_community(&self, id: &str, chat_id: &str) -> Result<()>;
}
