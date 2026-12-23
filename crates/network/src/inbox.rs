//! What an account finds again outside its chats: mentions of it, messages
//! it kept, notes on people, and what its groups plan.

use async_trait::async_trait;
use crm_chat_core::{NewEvent, NotedPage, PlannedEvent};

use crate::{Error, MaybeSendSync, Result};

/// The messages that mention the account, from all its chats
/// (`mentionsInbox`).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait MentionsInbox: MaybeSendSync {
    /// Newest first; a page's `next` is `from` for the one after it.
    async fn mentions_of_me(&self, id: &str, from: Option<&str>) -> Result<NotedPage>;

    /// Takes one off the list; the message stays.
    async fn drop_mention(&self, id: &str, message_id: &str) -> Result<()>;
}

/// Messages kept for later, where the network keeps them with the account
/// and in their chats (`keepMessages`). Not
/// [`SavedMessages`](crate::SavedMessages), which is a chat with oneself.
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait KeptMessages: MaybeSendSync {
    /// Last kept first.
    async fn kept_messages(&self, id: &str, from: Option<&str>) -> Result<NotedPage>;

    async fn keep_message(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
        keep: bool,
    ) -> Result<()>;
}

/// The account's own notes on people, which nobody else sees
/// (`personNotes`).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait PersonNotes: MaybeSendSync {
    /// The note on a user, "" for none. Where the client answers from what
    /// it kept and the network says otherwise, `LiveEvent::PersonNote`
    /// follows.
    async fn person_note(&self, id: &str, user: &str) -> Result<String>;

    /// "" removes it.
    async fn set_person_note(&self, id: &str, user: &str, text: &str) -> Result<()>;
}

/// What a group plans (`groupEvents`).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait GroupEvents: MaybeSendSync {
    /// Those on now and to come, soonest first.
    async fn group_events(&self, id: &str, chat_id: &str) -> Result<Vec<PlannedEvent>>;

    /// Says the account comes, or no longer does.
    async fn join_event(&self, id: &str, chat_id: &str, event: &str, come: bool) -> Result<()>;

    /// Whether [`make_event`](Self::make_event) works (`makeEvents`).
    fn makes_events(&self) -> bool {
        false
    }

    /// Plans something in the group, for everyone in it to see. By default
    /// unsupported.
    async fn make_event(&self, id: &str, chat_id: &str, event: &NewEvent) -> Result<()> {
        let _ = (id, chat_id, event);
        Err(Error::unsupported("makeEvents"))
    }
}
