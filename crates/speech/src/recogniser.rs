//! What turns a recording into words.

use std::path::PathBuf;

use crate::catalog::{Catalog, ModelFile, Pack};
use crate::route::Likely;
use crate::words::Words;

/// Why a recording has no text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// The person stopped it.
    Cancelled,
    /// The pack for this language is not on the device.
    Needs(&'static Pack, String),
    /// No pack is: nothing can be told about the recording yet.
    NoPacks,
    /// No words, or in a language no pack knows.
    NoWords,
    Failed(String),
}

impl From<String> for Failure {
    fn from(why: String) -> Self {
        Self::Failed(why)
    }
}

/// Where the unpacked files are.
pub type Files<'a> = &'a dyn Fn(&ModelFile) -> PathBuf;

/// A recogniser and its packs. Every call is long work, made on a thread
/// that may block; [`crate::Speech`] makes one at a time.
pub trait Recogniser: Send + Sync {
    fn catalog(&self) -> &'static Catalog;

    /// Which languages the start of a recording may be in, the likeliest
    /// first; empty when there is too little speech to tell.
    fn languages(&self, files: Files<'_>, start: &[f32]) -> Result<Vec<Likely>, Failure>;

    /// The words of `sound` in one of `codes` (several: the surest of them,
    /// for each part). `more` is given the words of each part as it is done,
    /// and answers whether to go on.
    fn words(
        &self,
        files: Files<'_>,
        pack: &'static Pack,
        codes: &[&str],
        sound: &[f32],
        more: &mut dyn FnMut(Words) -> bool,
    ) -> Result<(), Failure>;

    /// Lets go of what it holds in memory.
    fn rest(&self);
}
