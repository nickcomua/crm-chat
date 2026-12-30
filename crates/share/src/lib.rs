//! What the app does across networks, on the network trait alone: sending a
//! message again in any chat ([`forward`]), and stickers of one network on
//! another ([`stickers`]), and the person's contacts and the people they
//! joined across networks ([`people`]), and where ghost mode is on
//! ([`ghost`]), and what was read from a notification in it ([`noticed`]),
//! which chats of one's own accounts are the same ([`own_chats`]), and
//! which chats are shown, count and notify ([`shown`]). The desktop and Android shells and
//! the browser build run the same commands ([`run`]); a [`Hub`] hands over
//! the networks.

mod carry;
#[cfg(not(target_os = "emscripten"))]
pub mod faces;
mod files;
pub mod forward;
pub mod ghost;
pub mod noticed;
pub mod own_chats;
pub mod people;
pub mod shown;
mod song;
pub mod stickers;

use std::path::PathBuf;
use std::sync::Arc;

use crm_chat_core::Network as Name;
use crm_chat_network::{Error, Network, Result};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The shell's networks, and where the app keeps its own files.
pub trait Hub: crm_chat_network::MaybeSendSync {
    fn network(&self, name: &str) -> Result<Arc<dyn Network>>;

    /// The folder of the kept stickers.
    fn stickers(&self) -> Result<PathBuf>;

    /// The file of the person's contacts and joined people ([`people`]),
    /// beside the stickers' folder.
    fn people(&self) -> Result<PathBuf> {
        Ok(self.stickers()?.with_file_name(people::FILE))
    }

    /// The file of where ghost mode is on ([`ghost`]), beside it.
    fn ghost(&self) -> Result<PathBuf> {
        Ok(self.stickers()?.with_file_name(ghost::FILE))
    }

    /// The file of what was read on this device only ([`noticed`]).
    fn read_here(&self) -> Result<PathBuf> {
        Ok(self.stickers()?.with_file_name(noticed::FILE))
    }

    /// The file of the chats several of one's own accounts have
    /// ([`own_chats`]).
    fn own_chats(&self) -> Result<PathBuf> {
        Ok(self.stickers()?.with_file_name(own_chats::FILE))
    }

    /// The file of which chats are shown and notify ([`shown`]).
    fn shown(&self) -> Result<PathBuf> {
        Ok(self.stickers()?.with_file_name(shown::FILE))
    }
}

/// An account of a network.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct At {
    pub network: String,
    pub account: String,
    /// The chat, where one is meant.
    #[serde(default)]
    pub chat: String,
}

/// The commands, by name: the same in every shell.
pub const COMMANDS: &[&str] = &[
    "forward_across",
    "forward_stage",
    "sticker_shelf",
    "sticker_save",
    "sticker_remove",
    "sticker_file",
    "sticker_send",
    "people_book",
    "people_import",
    "people_phone",
    "people_forget",
    "people_matching",
    "people_account",
    "people_join",
    "people_split",
    "people_apart",
    "people_add",
    "people_change",
    "people_saved",
    "people_delete",
    "people_undo",
    "people_export",
    "ghost_rules",
    "read_here",
    "seen_here",
    "own_chats",
    "shown_rules",
    "shown_talk",
];

/// Runs one of [`COMMANDS`] with the page's arguments; answers its JSON.
/// `now` is the time in milliseconds.
pub async fn run(hub: &dyn Hub, command: &str, args: Value, now: i64) -> Result<Value> {
    match command {
        "forward_across" => json(forward::across(hub, read(args)?).await?),
        "forward_stage" => json(forward::stage(&read::<Job>(args)?.job)),
        "sticker_shelf" => json(stickers::shelf(hub).await?),
        "sticker_save" => json(stickers::save(hub, read(args)?, now).await?),
        "sticker_remove" => json(stickers::remove(hub, read::<Key>(args)?.key).await?),
        "sticker_file" => json(stickers::file(hub, read::<Key>(args)?.key).await?),
        "sticker_send" => json(stickers::send(hub, read(args)?, now).await?),
        "ghost_rules" => json(ghost::set(hub, read(args)?).await?),
        "shown_rules" => json(shown::rules(hub, read(args)?).await?),
        "shown_talk" => json(shown::talk(hub, read(args)?).await?),
        "read_here" => json(noticed::run(hub, read(args)?).await?),
        "seen_here" => json(noticed::tell(hub, read(args)?).await?),
        "own_chats" => json(own_chats::run(hub, read(args)?).await?),
        command if people::COMMANDS.contains(&command) => {
            json(people::run(hub, command, read(args)?, now).await?)
        }
        _ => Err(Error::unsupported(command)),
    }
}

#[derive(Deserialize)]
struct Job {
    job: String,
}

#[derive(Deserialize)]
struct Key {
    key: String,
}

fn read<T: DeserializeOwned>(args: Value) -> Result<T> {
    serde_json::from_value(args).map_err(|error| Error::new(format!("wrong arguments: {error}")))
}

fn json(value: impl Serialize) -> Result<Value> {
    serde_json::to_value(value).map_err(|error| Error::new(error.to_string()))
}

/// The network's name as people write it.
pub(crate) fn title(name: Name) -> &'static str {
    name.title()
}

/// The future's result, if it comes in time: by tokio's timers, or in the
/// browser, where there are none, by the page's.
#[cfg(not(target_os = "emscripten"))]
pub(crate) async fn within<F: std::future::Future>(
    longest: std::time::Duration,
    future: F,
) -> Option<F::Output> {
    tokio::time::timeout(longest, future).await.ok()
}

#[cfg(target_os = "emscripten")]
pub(crate) use crm_chat_telegram::within;

/// Runs work on files or pictures where it may take its time: a thread of
/// its own, or in the browser the stack its file system can suspend.
#[cfg(not(target_os = "emscripten"))]
pub(crate) async fn aside<T: Send + 'static>(
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|_| Error::new("The file could not be read."))?
}

#[cfg(target_os = "emscripten")]
pub(crate) async fn aside<T: 'static>(work: impl FnOnce() -> Result<T> + 'static) -> Result<T> {
    crm_chat_telegram::blocking(work).await
}
