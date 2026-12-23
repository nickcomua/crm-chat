//! Voice and round video messages as text, on this device
//! (`docs/plans/voice-to-text.md`): for every network, since all it needs is
//! the message's file. The recording is sent nowhere; the only thing fetched
//! is a model, when the person asks for it.
//!
//! - [`Recogniser`]: what turns sound into words, behind a trait, with its
//!   [`Catalog`] of downloads. The one there is, [`tiny`], is Telegram's
//!   TinyASR, GPL-3.0-or-later: only with the feature `gpl-speech`.
//! - [`Speech`]: the app's side of it: the settings, the downloads, one
//!   recording at a time on a thread of its own, and the texts kept.
//! - [`audio`]: any recording as the samples a recogniser takes.
//! - [`route`]: which language and which pack a recording is for.

pub mod audio;
pub mod catalog;
mod download;
#[cfg(feature = "gpl-speech")]
mod files;
#[cfg(all(test, not(feature = "gpl-speech")))]
mod files;
mod kept;
mod opus;
#[cfg(any(test, feature = "posed"))]
pub mod posed;
pub mod recogniser;
pub mod route;
mod service;
mod settings;
#[cfg(feature = "gpl-speech")]
pub mod tiny;
mod words;

pub use catalog::{Catalog, ModelFile, Pack};
pub use kept::Place;
pub use recogniser::{Failure, Recogniser};
pub use service::{folder, Heard, Language, Reports, Speech, State, Status};
pub use settings::{Settings, Source};
pub use words::Words;

/// The recogniser of this build; none without one it may contain.
pub fn built_in() -> Option<Box<dyn Recogniser>> {
    #[cfg(feature = "gpl-speech")]
    return Some(Box::new(tiny::Tiny::default()));
    #[cfg(not(feature = "gpl-speech"))]
    None
}
