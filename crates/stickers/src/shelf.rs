//! The stickers kept in the app: those the user saved from any network, and
//! those sent lately. They are the app's own files, so they outlive the
//! message, the chat and the session they came from.

use std::fs;
use std::path::{Path, PathBuf};

use crm_chat_core::StickerFormat;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{format, Error};

/// How many recent stickers are kept.
const RECENT: usize = 48;

/// Larger files are no stickers.
const MOST_BYTES: usize = 8 * 1024 * 1024;

/// A sticker about to be kept: its file and what its network said of it.
#[derive(Debug, Clone, Default)]
pub struct Sticker {
    pub bytes: Vec<u8>,
    pub emoji: String,
    pub name: String,
    pub width: i32,
    pub height: i32,
    /// The network it came from.
    pub network: String,
}

/// A sticker in the app, as the page and the index know it. `key` names its
/// file: the hash of its bytes, so the same sticker is kept once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Kept {
    pub key: String,
    pub format: StickerFormat,
    pub mime: String,
    #[serde(default)]
    pub emoji: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub width: i32,
    #[serde(default)]
    pub height: i32,
    #[serde(default)]
    pub network: String,
    /// When the user saved it, in milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saved: Option<i64>,
    /// When it was last sent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub used: Option<i64>,
}

/// The folder of kept stickers. Callers run one change at a time.
pub struct Shelf {
    folder: PathBuf,
}

impl Shelf {
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self {
            folder: folder.into(),
        }
    }

    fn index(&self) -> PathBuf {
        self.folder.join("stickers.json")
    }

    /// Every kept sticker. An index that cannot be read is an error, not an
    /// empty shelf: the next change would lose the user's stickers.
    pub fn all(&self) -> Result<Vec<Kept>, Error> {
        match fs::read(self.index()) {
            Ok(text) => serde_json::from_slice(&text)
                .map_err(|_| Error::new("the list of saved stickers cannot be read")),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(error) => Err(kept(&error)),
        }
    }

    /// The saved ones, the newest first.
    pub fn saved(&self) -> Result<Vec<Kept>, Error> {
        let mut all = self.all()?;
        all.retain(|sticker| sticker.saved.is_some());
        all.sort_by_key(|sticker| std::cmp::Reverse(sticker.saved));
        Ok(all)
    }

    /// The ones sent lately, the last first.
    pub fn recent(&self) -> Result<Vec<Kept>, Error> {
        let mut all = self.all()?;
        all.retain(|sticker| sticker.used.is_some());
        all.sort_by_key(|sticker| std::cmp::Reverse(sticker.used));
        all.truncate(RECENT);
        Ok(all)
    }

    /// Saves a sticker for good.
    pub fn save(&self, sticker: &Sticker, now: i64) -> Result<Kept, Error> {
        self.keep(sticker, |kept| {
            kept.saved.get_or_insert(now);
        })
    }

    /// Notes that a sticker was sent.
    pub fn used(&self, sticker: &Sticker, now: i64) -> Result<Kept, Error> {
        self.keep(sticker, |kept| kept.used = Some(now))
    }

    /// Takes a sticker from the saved ones. A recent one stays recent.
    pub fn remove(&self, key: &str) -> Result<(), Error> {
        let mut all = self.all()?;
        for sticker in &mut all {
            if sticker.key == key {
                sticker.saved = None;
            }
        }
        self.write(all)
    }

    /// A kept sticker's file.
    pub fn file(&self, key: &str) -> Result<PathBuf, Error> {
        let sticker = self.find(key)?;
        Ok(self.path(&sticker))
    }

    /// A kept sticker with its bytes.
    pub fn open(&self, key: &str) -> Result<Sticker, Error> {
        let sticker = self.find(key)?;
        Ok(Sticker {
            bytes: fs::read(self.path(&sticker)).map_err(|error| kept(&error))?,
            emoji: sticker.emoji,
            name: sticker.name,
            width: sticker.width,
            height: sticker.height,
            network: sticker.network,
        })
    }

    fn find(&self, key: &str) -> Result<Kept, Error> {
        self.all()?
            .into_iter()
            .find(|sticker| sticker.key == key)
            .ok_or_else(|| Error::new("this sticker is no longer saved"))
    }

    fn path(&self, sticker: &Kept) -> PathBuf {
        self.folder.join(format!(
            "{}.{}",
            sticker.key,
            sticker.format.extension()
        ))
    }

    fn keep(&self, sticker: &Sticker, change: impl FnOnce(&mut Kept)) -> Result<Kept, Error> {
        if sticker.bytes.len() > MOST_BYTES {
            return Err(Error::new("this sticker is too large to save"));
        }
        let format = format(&sticker.bytes)
            .ok_or_else(|| Error::new("this sticker's file cannot be read"))?;
        let key: String = Sha256::digest(&sticker.bytes)[..16]
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let mut all = self.all()?;
        let at = all.iter().position(|kept| kept.key == key);
        let mut kept = match at {
            Some(at) => all.remove(at),
            None => Kept {
                key,
                format,
                mime: format.mime().to_owned(),
                emoji: String::new(),
                name: String::new(),
                width: sticker.width,
                height: sticker.height,
                network: sticker.network.clone(),
                saved: None,
                used: None,
            },
        };
        // A later copy may say more than the first did.
        if kept.emoji.is_empty() {
            kept.emoji.clone_from(&sticker.emoji);
        }
        if kept.name.is_empty() {
            kept.name.clone_from(&sticker.name);
        }
        change(&mut kept);
        fs::create_dir_all(&self.folder).map_err(|error| self::kept(&error))?;
        put(&self.path(&kept), &sticker.bytes)?;
        all.push(kept.clone());
        self.write(all)?;
        Ok(kept)
    }

    /// Writes the index, and only then drops the files nothing names.
    fn write(&self, mut all: Vec<Kept>) -> Result<(), Error> {
        all.sort_by_key(|sticker| std::cmp::Reverse(sticker.used));
        let mut recent = 0;
        for sticker in &mut all {
            if sticker.used.is_some() {
                recent += 1;
                if recent > RECENT {
                    sticker.used = None;
                }
            }
        }
        let (stay, go): (Vec<_>, Vec<_>) = all
            .into_iter()
            .partition(|sticker| sticker.saved.is_some() || sticker.used.is_some());
        let text = serde_json::to_vec(&stay).map_err(|error| Error::new(error.to_string()))?;
        put(&self.index(), &text)?;
        for sticker in go {
            let _ = fs::remove_file(self.path(&sticker));
        }
        Ok(())
    }
}

/// Writes a file whole or not at all.
fn put(path: &Path, bytes: &[u8]) -> Result<(), Error> {
    let half = path.with_extension("part");
    fs::write(&half, bytes)
        .and_then(|()| fs::rename(&half, path))
        .map_err(|error| kept(&error))
}

fn kept(error: &std::io::Error) -> Error {
    Error::new(format!("the saved stickers cannot be opened: {error}"))
}

#[cfg(test)]
mod tests {
    use super::{Shelf, Sticker, RECENT};

    fn shelf(name: &str) -> Shelf {
        let folder =
            std::env::temp_dir().join(format!("crm-chat-shelf-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        Shelf::new(folder)
    }

    fn sticker(number: usize) -> Sticker {
        Sticker {
            bytes: format!("GIF89a{number}").into_bytes(),
            emoji: "🙂".into(),
            network: "whatsapp".into(),
            ..Sticker::default()
        }
    }

    #[test]
    fn a_saved_sticker_stays_with_its_file() {
        let shelf = shelf("saved");
        assert_eq!(shelf.saved(), Ok(vec![]));
        let kept = shelf.save(&sticker(1), 5).unwrap();
        assert_eq!(kept.mime, "image/gif");
        // The same sticker again is the same one.
        shelf.save(&sticker(1), 9).unwrap();
        assert_eq!(shelf.saved().unwrap(), vec![kept.clone()]);
        assert_eq!(shelf.open(&kept.key).unwrap().bytes, b"GIF89a1");
        assert_eq!(shelf.recent(), Ok(vec![]));

        shelf.remove(&kept.key).unwrap();
        assert_eq!(shelf.saved(), Ok(vec![]));
        assert!(shelf.open(&kept.key).is_err());
    }

    #[test]
    fn recent_ones_make_room_and_saved_ones_stay() {
        let shelf = shelf("recent");
        let first = shelf.save(&sticker(0), 1).unwrap();
        for number in 0..RECENT + 5 {
            shelf.used(&sticker(number), 10 + number as i64).unwrap();
        }
        let recent = shelf.recent().unwrap();
        assert_eq!(recent.len(), RECENT);
        assert_eq!(recent[0].used, Some(10 + RECENT as i64 + 4));
        assert_eq!(shelf.saved().unwrap()[0].key, first.key);
        assert!(shelf.file(&first.key).unwrap().exists());
        // The index, and one file for each sticker still kept.
        let files = std::fs::read_dir(&shelf.folder).unwrap().count();
        assert_eq!(files, 1 + RECENT + 1);
    }

    #[test]
    fn a_broken_index_loses_nothing() {
        let shelf = shelf("broken");
        shelf.save(&sticker(1), 1).unwrap();
        std::fs::write(shelf.index(), b"{").unwrap();
        assert!(shelf.save(&sticker(2), 2).is_err());
        assert_eq!(std::fs::read(shelf.index()).unwrap(), b"{");
    }

    #[test]
    fn what_is_no_sticker_is_not_kept() {
        let text = Sticker {
            bytes: b"hello".to_vec(),
            ..Sticker::default()
        };
        assert!(shelf("text").save(&text, 1).is_err());
    }
}
