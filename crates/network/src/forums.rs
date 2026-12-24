//! Making a forum and running it from the app: its topics, the groups they
//! stand in, and what becomes of them. Reading a forum, and renaming a
//! topic, is [`Forums`](crate::Forums); who may come in is
//! [`InviteLinks`](crate::InviteLinks); leaving a forum and taking it down
//! is [`GroupAdmin`](crate::GroupAdmin).

use async_trait::async_trait;
use crm_chat_core::{ForumRule, NewTopic, TopicGroup, TopicInfo, Upload};

use crate::{MaybeSendSync, Result};

/// A forum made and run from the app (`runForums`). A network with it lets
/// [`edit_topic`](crate::Forums::edit_topic) change a topic's name, and
/// [`delete_group`](crate::GroupAdmin::delete_group) take the forum down.
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait RunForums: MaybeSendSync {
    /// Makes a forum of this account's own; answers its chat id once it is
    /// in the list.
    async fn new_forum(&self, id: &str, title: &str, photo: Option<Upload>) -> Result<String>;

    async fn forum_rule(&self, id: &str, chat_id: &str) -> Result<ForumRule>;

    async fn new_topic(&self, id: &str, chat_id: &str, topic: &NewTopic) -> Result<TopicInfo>;

    /// Deletes a topic with all that is written in it, for everyone. It
    /// cannot be taken back.
    async fn delete_topic(&self, id: &str, chat_id: &str, topic_id: i32) -> Result<()>;

    /// The groups topics can stand in, in their order, empty ones too.
    async fn topic_groups(&self, id: &str, chat_id: &str) -> Result<Vec<TopicGroup>>;

    async fn new_topic_group(&self, id: &str, chat_id: &str, name: &str) -> Result<TopicGroup>;

    async fn rename_topic_group(
        &self,
        id: &str,
        chat_id: &str,
        group: &str,
        name: &str,
    ) -> Result<()>;

    /// Its topics stay, in no group.
    async fn delete_topic_group(&self, id: &str, chat_id: &str, group: &str) -> Result<()>;
}
