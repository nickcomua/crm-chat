//! What a network adds to the open chat and to typing in it: going to what
//! the account has not seen, naming people, reactions seen in full, videos
//! that play while they come, and GIFs.
//!
//! What fits one of these on another network: Discord keeps the mentions of
//! a channel and has saved GIFs and a GIF search; WhatsApp names the people
//! of a group and says who reacted; every network with ranged downloads can
//! be [`Streaming`].

use async_trait::async_trait;
use crm_chat_core::{
    GifItem, GifPage, Mentionable, Message, ReactorPage, SendOptions, UnseenKind, VideoQuality,
};

use crate::vocabulary::SAVE_GIFS;
use crate::{Error, MaybeSendSync, Result};

/// The mentions of the account in a chat, and the reactions to its
/// messages, that it has not seen (`unseenMentions`, `unseenReactions`).
/// How many there are is the chat's row's (`ChatPreview::mentions`,
/// `ChatPreview::reactions`).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait Unseen: MaybeSendSync {
    /// The kinds the network keeps count of.
    fn unseen_kinds(&self) -> &'static [UnseenKind];

    /// The messages with one, oldest first, at most the hundred newest.
    /// Asking sees nothing: `mark_read` with a message's id does, as does
    /// [`see_all`](Self::see_all).
    async fn unseen(&self, id: &str, chat_id: &str, kind: UnseenKind) -> Result<Vec<String>>;

    /// All of the kind in the chat are seen.
    async fn see_all(&self, id: &str, chat_id: &str, kind: UnseenKind) -> Result<()>;
}

/// Whom a message being written in a chat can name (`suggestMentions`).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait NamePeople: MaybeSendSync {
    /// The chat's people whose name or handle starts with `query`, likely
    /// ones first; with "" the first few. None in a chat where nobody can
    /// be named.
    async fn mentionable(&self, id: &str, chat_id: &str, query: &str) -> Result<Vec<Mentionable>>;
}

/// The hashtags the account wrote before (`hashtags`).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait Hashtags: MaybeSendSync {
    /// Those that start with `prefix`, without the "#".
    async fn hashtags(&self, id: &str, prefix: &str) -> Result<Vec<String>>;
}

/// Who reacted to a message, one by one (`whoReacted`).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait WhoReacted: MaybeSendSync {
    /// Newest first; with `emoji` only that reaction's. A chat that hides
    /// it (a channel) answers an error that says so.
    async fn who_reacted(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
        emoji: Option<&str>,
        from: Option<&str>,
    ) -> Result<ReactorPage>;
}

/// The reaction a double tap gives, kept with the account on the network
/// (`quickReaction`). Elsewhere the page keeps it on this device.
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait QuickReaction: MaybeSendSync {
    async fn quick_reaction(&self, id: &str) -> Result<String>;
    async fn set_quick_reaction(&self, id: &str, emoji: &str) -> Result<()>;
}

/// A piece of a file, and the whole's size.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FilePiece {
    /// From the offset asked for; shorter than asked at the end only.
    pub bytes: Vec<u8>,
    pub total: u64,
}

/// Files that can be read while they are still coming, from any place in
/// them (`streaming`): a video starts at once, and goes to where it is
/// dragged.
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait Streaming: MaybeSendSync {
    /// At most `length` bytes of the file from `offset`, fetching just
    /// what is not here. Past the end, no bytes.
    async fn file_piece(
        &self,
        id: &str,
        file_id: i32,
        offset: u64,
        length: u64,
    ) -> Result<FilePiece>;

    /// The player let go of the file: nothing more of it is fetched for it.
    async fn stop_streaming(&self, id: &str, file_id: i32) -> Result<()> {
        let _ = (id, file_id);
        Ok(())
    }

    /// The sizes the network keeps a message's video in, largest first;
    /// empty when only the one sent.
    async fn video_qualities(
        &self,
        id: &str,
        chat_id: &str,
        message_id: &str,
    ) -> Result<Vec<VideoQuality>> {
        let _ = (id, chat_id, message_id);
        Ok(Vec::new())
    }
}

/// The account's saved GIFs, and a search for others (`gifs`).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait Gifs: MaybeSendSync {
    /// Whether the network keeps GIFs for the account (`saveGifs`): the
    /// three calls below. Without it there is the search alone.
    fn saves(&self) -> bool {
        true
    }

    /// The saved ones, last used first.
    async fn saved_gifs(&self, id: &str) -> Result<Vec<GifItem>> {
        let _ = id;
        Err(Error::unsupported(SAVE_GIFS))
    }

    /// Saves the GIF of a message.
    async fn save_gif(&self, id: &str, chat_id: &str, message_id: &str) -> Result<()> {
        let _ = (id, chat_id, message_id);
        Err(Error::unsupported(SAVE_GIFS))
    }

    /// Takes a saved GIF off the list.
    async fn unsave_gif(&self, id: &str, gif: &GifItem) -> Result<()> {
        let _ = (id, gif);
        Err(Error::unsupported(SAVE_GIFS))
    }

    /// GIFs for a query, "" for those in fashion. A page's `next` is
    /// `from` for the one after it.
    async fn search_gifs(&self, id: &str, query: &str, from: Option<&str>) -> Result<GifPage>;

    /// Sends a GIF one of these answered; see
    /// [`send_message`](crate::Network::send_message).
    async fn send_gif(
        &self,
        id: &str,
        chat_id: &str,
        gif: &GifItem,
        reply_to: Option<&str>,
        options: &SendOptions,
    ) -> Result<Message>;
}
