//! The texts made on this device, kept with the messages they are of.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crm_chat_core::Transcript;
use serde::{Deserialize, Serialize};

/// A message of any network.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    pub account: String,
    pub chat_id: String,
    pub message_id: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct Row {
    #[serde(flatten)]
    place: Place,
    transcript: Transcript,
}

/// Writes a file in one step: a crash leaves the old one.
pub(crate) fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let failed = |_| "This could not be saved on this device.".to_owned();
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(failed)?;
    }
    let new = path.with_extension("new");
    std::fs::write(&new, bytes).map_err(failed)?;
    std::fs::rename(&new, path).map_err(failed)
}

/// `transcripts.json`.
pub(crate) struct Kept {
    path: PathBuf,
    all: BTreeMap<Place, Transcript>,
}

impl Kept {
    pub fn open(path: PathBuf) -> Self {
        let rows: Vec<Row> = std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let all = rows
            .into_iter()
            .map(|row| (row.place, row.transcript))
            .collect();
        Self { path, all }
    }

    pub fn get(&self, place: &Place) -> Option<&Transcript> {
        self.all.get(place)
    }

    pub fn len(&self) -> usize {
        self.all.len()
    }

    pub fn keep(&mut self, place: Place, transcript: Transcript) -> Result<(), String> {
        self.all.insert(place, transcript);
        self.save()
    }

    /// Forgets the texts `gone` names; answers how many.
    pub fn forget(&mut self, gone: impl Fn(&Place) -> bool) -> Result<usize, String> {
        let before = self.all.len();
        self.all.retain(|place, _| !gone(place));
        let count = before - self.all.len();
        if count > 0 {
            self.save()?;
        }
        Ok(count)
    }

    fn save(&self) -> Result<(), String> {
        let rows: Vec<Row> = self
            .all
            .iter()
            .map(|(place, transcript)| Row {
                place: place.clone(),
                transcript: transcript.clone(),
            })
            .collect();
        let bytes = serde_json::to_vec(&rows).map_err(|error| error.to_string())?;
        write(&self.path, &bytes)
    }
}
