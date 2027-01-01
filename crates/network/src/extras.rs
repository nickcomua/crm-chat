//! What comes with some messages: a bot's buttons, who read it, the link's
//! card, checklists, effects, long posts. The types are
//! `crates/core/src/extras.rs`, `sending.rs` and `article.rs`; shared by
//! every network as the other capabilities are.

use async_trait::async_trait;
use crm_chat_core::{
    Article, BigEmoji, BotMenu, ButtonAnswer, ChatKeyboard, FoundMessage, LinkCard, LinkPreview,
    Message, MessageEffect, ReadBy,
};

use crate::{Error, MaybeSendSync, Result};

/// Bots: the buttons under their messages, their keyboards and commands
/// (`bots`). The buttons come with the message
/// ([`Extras::buttons`](crm_chat_core::Extras)), a keyboard as
/// `LiveEvent::Keyboard`. Nothing here pays, and nothing opens a page: the
/// app does, once the person said yes.
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait Bots: MaybeSendSync {
    /// Tells the bot its button (`ButtonDoes::Answer`) was pressed; answers
    /// what it says to that.
    async fn press_button(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        button: &str,
    ) -> Result<ButtonAnswer>;

    /// What the chat's bots offer; nothing in a chat without one.
    async fn bot_menu(&self, id: &str, chat_id: &str) -> Result<BotMenu>;

    /// The keyboard the chat shows now.
    async fn chat_keyboard(&self, id: &str, chat_id: &str) -> Result<Option<ChatKeyboard>>;

    /// Starts the bot, with the word its link had
    /// ([`LinkTarget::Bot`](crm_chat_core::LinkTarget)) or "".
    async fn start_bot(&self, id: &str, chat_id: &str, start: &str) -> Result<Message>;

    /// A bot is started before it is written to, and may show a keyboard
    /// (`startBots`).
    fn starts(&self) -> bool {
        true
    }

    /// A command is not a message but something the bot is asked to do
    /// (`runCommands`): it goes by [`run_command`](Self::run_command), and
    /// [`bot_menu`](Self::bot_menu) is asked for once a `/` is typed, not
    /// whenever a chat opens.
    fn runs_commands(&self) -> bool {
        false
    }

    /// Has a bot do what `text` says, `/name` and what it takes. What is
    /// wrong with it is said before anything is sent.
    async fn run_command(&self, id: &str, chat_id: &str, text: &str) -> Result<ButtonAnswer> {
        let _ = (id, chat_id, text);
        Err(Error::unsupported("runCommands"))
    }
}

/// Who has read a message of this account's, and when (`readBy`).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait Readers: MaybeSendSync {
    async fn read_by(&self, id: &str, chat_id: &str, message: &str) -> Result<ReadBy>;
}

/// Messages this account marked with a star, for itself alone
/// (`starMessages`). A message says it has one
/// ([`Extras::starred`](crm_chat_core::Extras)), and a star put on or taken
/// off elsewhere comes as `LiveEvent::Extras`.
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait Stars: MaybeSendSync {
    async fn set_starred(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        starred: bool,
    ) -> Result<()>;

    /// The starred messages of every chat, the newest message first.
    async fn starred(&self, id: &str) -> Result<Vec<FoundMessage>>;
}

/// The card of a link before the text is sent (`linkCard`). What was chosen
/// goes with it as `SendOptions::link`.
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait LinkCards: MaybeSendSync {
    /// The card `text` would get, made as `choice` says; `None` for none.
    async fn link_card(
        &self,
        id: &str,
        chat_id: &str,
        text: &str,
        choice: &LinkCard,
    ) -> Result<Option<LinkPreview>>;

    /// Whether the card can be big or small, over the text or under it
    /// (`linkCardLayout`), and not only left out.
    fn layouts(&self) -> bool {
        false
    }
}

/// Checklists (`checklists`): they are shown wherever they come
/// ([`Extras::checklist`](crm_chat_core::Extras)); this ticks them.
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait Checklists: MaybeSendSync {
    /// Ticks (`done`) or unticks one task.
    async fn mark_task(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        task: i32,
        done: bool,
    ) -> Result<()>;

    async fn add_task(&self, id: &str, chat_id: &str, message: &str, text: &str) -> Result<()>;
}

/// Animations over the chat: those a message is sent with, and a reaction's
/// (`messageEffects`).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait Effects: MaybeSendSync {
    /// Those a message to a person can be sent with
    /// (`SendOptions::effect`).
    async fn message_effects(&self, id: &str) -> Result<Vec<MessageEffect>>;

    /// One of them, also one that is no longer offered.
    async fn message_effect(&self, id: &str, effect: &str) -> Result<MessageEffect>;

    /// What plays when this reaction is given; `None` for none.
    async fn reaction_animation(&self, id: &str, emoji: &str) -> Result<Option<BigEmoji>> {
        let _ = (id, emoji);
        Ok(None)
    }
}

/// Long posts read in the app (`articles`).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait Articles: MaybeSendSync {
    /// A web page as the network has made it readable; `None` for one it
    /// has not. Asks the network, never the site.
    async fn article(&self, id: &str, url: &str) -> Result<Option<Article>>;

    /// All of a message that is an article and came cut short
    /// ([`Article::cut`]).
    async fn whole_message(&self, id: &str, chat_id: &str, message: &str) -> Result<Article> {
        let _ = (id, chat_id, message);
        Err(Error::unsupported("articles"))
    }
}
