//! What an account's files take on this device, and clearing them
//! (`storage`).
//!
//! TDLib facts (td_api.tl): `getStorageStatistics` counts the files it
//! downloaded by chat and type; `optimizeStorage` deletes them by type, chat
//! and time of last use. A deleted one is downloaded again when opened.
//! -1 for a limit means TDLib's own, which would delete more than was asked:
//! every limit is given.
//!
//! Never deleted, as they may be nowhere else (and counted as `only_here`):
//! - `kept/`: others' deleted messages' files and self-destructing media;
//! - files of secret chats and TDLib's own copies of self-destructing media;
//! - `history/files/`, the links to files of messages someone may delete
//!   later (`history.rs`), when TDLib's copy of the file was gone before the
//!   clearing, or the message has an auto-delete timer.
//!
//! The other links are a second name of the file TDLib deletes, so the space
//! is free only once they go too. A message may have been deleted by its
//! sender without this device having heard of it: groups and channels tell
//! only when asked, so each with a link is asked first.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crm_chat_core::{StorageChat, StorageClear, StorageKind, StoragePart, StorageUse};
use tdlib_rs::{enums, functions, types};

use crate::history::{files_dir, link_owner};
use crate::refusals::refusal;
use crate::rt::{self, blocking};
use crate::{chat_tdlib_id, public_error, Client};
use enums::FileType;

/// How many chats are listed by name.
const CHATS: i32 = 100;

/// "No limit" for `optimizeStorage`: more than any device holds.
const NO_LIMIT: i64 = 1 << 50;

/// How long the chats asked for news before a clearing may take to tell of
/// deleted messages.
const NEWS: Duration = Duration::from_secs(3);

/// What a kind is made of. Types in none are not cleared.
const KINDS: [(StorageKind, &[FileType]); 6] = [
    (
        StorageKind::Photos,
        &[
            FileType::Photo,
            FileType::PhotoStory,
            FileType::LivePhotoVideo,
        ],
    ),
    (
        StorageKind::Videos,
        &[FileType::Video, FileType::VideoStory],
    ),
    (
        StorageKind::Voice,
        &[FileType::VoiceNote, FileType::VideoNote],
    ),
    (StorageKind::Music, &[FileType::Audio]),
    (StorageKind::Files, &[FileType::Document]),
    (
        StorageKind::Small,
        &[
            FileType::Animation,
            FileType::Sticker,
            FileType::Thumbnail,
            FileType::ProfilePhoto,
            FileType::Wallpaper,
        ],
    ),
];

fn kind_of(file_type: &FileType) -> Option<StorageKind> {
    KINDS
        .iter()
        .find(|(_, types)| types.contains(file_type))
        .map(|(kind, _)| *kind)
}

/// The types of the kinds asked for; every one that may go for none.
fn types_of(kinds: &[StorageKind]) -> Vec<FileType> {
    KINDS
        .iter()
        .filter(|(kind, _)| kinds.is_empty() || kinds.contains(kind))
        .flat_map(|(_, types)| types.iter().cloned())
        .collect()
}

/// Sizes and counts by kind, and by chat id, of what may be cleared, and
/// the size of what TDLib has and is never cleared.
struct Counted {
    parts: Vec<StoragePart>,
    chats: Vec<(i64, u64, u64)>,
    kept: u64,
}

fn counted(statistics: types::StorageStatistics) -> Counted {
    let mut parts: BTreeMap<StorageKind, (u64, u64)> = BTreeMap::new();
    let mut chats = Vec::new();
    let mut kept = 0;
    for chat in statistics.by_chat {
        let mut whole = (0, 0);
        for part in chat.by_file_type {
            let size = u64::try_from(part.size).unwrap_or_default();
            let count = u64::try_from(part.count).unwrap_or_default();
            let Some(kind) = kind_of(&part.file_type) else {
                kept += size;
                continue;
            };
            let sum = parts.entry(kind).or_default();
            *sum = (sum.0 + size, sum.1 + count);
            whole = (whole.0 + size, whole.1 + count);
        }
        if chat.chat_id != 0 && whole.0 > 0 {
            chats.push((chat.chat_id, whole.0, whole.1));
        }
    }
    chats.sort_by_key(|(_, size, _)| std::cmp::Reverse(*size));
    Counted {
        parts: parts
            .into_iter()
            .map(|(kind, (size, count))| StoragePart { kind, size, count })
            .collect(),
        chats,
        kept,
    }
}

/// Whether a file has no other name: TDLib's copy is gone.
#[cfg(all(unix, not(target_os = "emscripten")))]
fn alone(meta: &std::fs::Metadata) -> bool {
    std::os::unix::fs::MetadataExt::nlink(meta) == 1
}

/// Where files are copied and not linked, each may be the only one.
#[cfg(not(all(unix, not(target_os = "emscripten"))))]
fn alone(_: &std::fs::Metadata) -> bool {
    true
}

/// The links whose file has no other name, with their sizes.
fn lone_links(account_dir: &Path) -> Vec<(PathBuf, u64)> {
    std::fs::read_dir(files_dir(account_dir))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let meta = entry.metadata().ok()?;
            (meta.is_file() && alone(&meta)).then(|| (entry.path(), meta.len()))
        })
        .collect()
}

fn folder_size(folder: &Path) -> u64 {
    std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.metadata().ok())
        .filter(std::fs::Metadata::is_file)
        .map(|meta| meta.len())
        .sum()
}

fn owner(link: &Path) -> Option<(i64, i64)> {
    link_owner(link.file_name()?.to_str()?)
}

/// The chats with a link, to be asked for news.
fn linked_chats(account_dir: &Path) -> HashSet<i64> {
    std::fs::read_dir(files_dir(account_dir))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| owner(&entry.path()))
        .map(|(chat, _)| chat)
        .collect()
}

/// Deletes the links that became the file's only name by the clearing.
fn drop_links(account_dir: &Path, before: &HashSet<PathBuf>, timed: &HashSet<(i64, i64)>) {
    for (link, _) in lone_links(account_dir) {
        let keeps = before.contains(&link) || owner(&link).is_none_or(|at| timed.contains(&at));
        if !keeps {
            let _ = std::fs::remove_file(link);
        }
    }
}

impl Client {
    pub async fn storage(&self, id: &str) -> Result<StorageUse, String> {
        let client_id = self.ready_client(id)?;
        let enums::StorageStatistics::StorageStatistics(statistics) =
            functions::get_storage_statistics(CHATS, client_id)
                .await
                .map_err(public_error)?;
        self.storage_use(id, client_id, statistics).await
    }

    async fn storage_use(
        &self,
        id: &str,
        client_id: i32,
        statistics: types::StorageStatistics,
    ) -> Result<StorageUse, String> {
        let counted = counted(statistics);
        let mut chats = Vec::with_capacity(counted.chats.len());
        for (chat_id, size, count) in counted.chats {
            let title = match functions::get_chat(chat_id, client_id).await {
                Ok(enums::Chat::Chat(chat)) if !chat.title.is_empty() => chat.title,
                _ => "A chat that is gone".into(),
            };
            chats.push(StorageChat {
                chat_id: format!("{id}:{chat_id}"),
                title,
                size,
                count,
            });
        }
        let database = match functions::get_storage_statistics_fast(client_id).await {
            Ok(enums::StorageStatisticsFast::StorageStatisticsFast(fast)) => {
                u64::try_from(fast.database_size).unwrap_or_default()
            }
            Err(_) => 0,
        };
        let account_dir = self.root.join(id);
        let ours = blocking(move || {
            folder_size(&account_dir.join("kept"))
                + lone_links(&account_dir)
                    .iter()
                    .map(|(_, size)| size)
                    .sum::<u64>()
        })
        .await;
        Ok(StorageUse {
            parts: counted.parts,
            chats,
            database,
            only_here: counted.kept + ours,
        })
    }

    /// Asks the groups and channels with a link for what was deleted there,
    /// so that what others deleted is kept before the links go. Whether all
    /// of it can be known: not without a connection.
    async fn hear_of_deletes(&self, id: &str, client_id: i32) -> bool {
        if !matches!(self.connection(id), Ok(crm_chat_core::Connection::Ready)) {
            return false;
        }
        let account_dir = self.root.join(id);
        let linked = blocking(move || linked_chats(&account_dir)).await;
        let mut opened = Vec::new();
        for chat_id in linked {
            let Ok(enums::Chat::Chat(chat)) = functions::get_chat(chat_id, client_id).await else {
                continue;
            };
            if matches!(chat.r#type, enums::ChatType::Supergroup(_))
                && functions::open_chat(chat_id, client_id).await.is_ok()
            {
                opened.push(chat_id);
            }
        }
        if !opened.is_empty() {
            rt::sleep(NEWS).await;
        }
        for chat_id in opened {
            let _ = functions::close_chat(chat_id, client_id).await;
        }
        self.keep_changes(id, client_id).await;
        true
    }

    pub async fn clear_storage(
        &self,
        id: &str,
        clear: &StorageClear,
    ) -> Result<StorageUse, String> {
        let client_id = self.ready_client(id)?;
        let chats = clear
            .chats
            .iter()
            .map(|chat| chat_tdlib_id(id, chat))
            .collect::<Result<Vec<_>, _>>()?;
        let known = self.hear_of_deletes(id, client_id).await;
        let account_dir = self.root.join(id);
        let before = {
            let account_dir = account_dir.clone();
            blocking(move || {
                lone_links(&account_dir)
                    .into_iter()
                    .map(|(link, _)| link)
                    .collect::<HashSet<_>>()
            })
            .await
        };
        let all = clear.unused_days == 0;
        let limit = if all { 0 } else { NO_LIMIT };
        let enums::StorageStatistics::StorageStatistics(statistics) = functions::optimize_storage(
            limit,
            i32::try_from(clear.unused_days.min(3650) * 86_400).unwrap_or(i32::MAX),
            if all { 0 } else { i32::MAX },
            0,
            types_of(&clear.kinds),
            chats,
            Vec::new(),
            false,
            CHATS,
            client_id,
        )
        .await
        .map_err(refusal)?;
        if known {
            let timed = self.timed_messages(client_id);
            blocking(move || drop_links(&account_dir, &before, &timed)).await;
        }
        self.storage_use(id, client_id, statistics).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(file_type: FileType, size: i64) -> types::StorageStatisticsByFileType {
        types::StorageStatisticsByFileType {
            file_type,
            size,
            count: 1,
        }
    }

    #[test]
    fn what_destroys_itself_and_secret_chats_are_never_cleared() {
        let every = types_of(&[]);
        for kept in [
            FileType::Secret,
            FileType::SelfDestructingPhoto,
            FileType::SelfDestructingVideo,
            FileType::SelfDestructingVideoNote,
            FileType::SelfDestructingVoiceNote,
            FileType::SelfDestructingLivePhotoVideo,
            FileType::Unknown,
        ] {
            assert!(!every.contains(&kept), "{kept:?}");
        }
        assert_eq!(types_of(&[StorageKind::Music]), [FileType::Audio]);
    }

    #[test]
    fn sizes_are_by_kind_and_chat_and_what_is_kept_is_apart() {
        let chat = |chat_id, by_file_type| types::StorageStatisticsByChat {
            chat_id,
            size: 0,
            count: 0,
            by_file_type,
        };
        let sums = counted(types::StorageStatistics {
            size: 0,
            count: 0,
            by_chat: vec![
                chat(0, vec![part(FileType::ProfilePhoto, 3)]),
                chat(
                    7,
                    vec![part(FileType::Photo, 10), part(FileType::Secret, 5)],
                ),
                chat(8, vec![part(FileType::Photo, 20), part(FileType::Video, 1)]),
            ],
        });
        assert_eq!(sums.chats, [(8, 21, 2), (7, 10, 1)]);
        assert_eq!(sums.kept, 5);
        let kinds: Vec<_> = sums.parts.iter().map(|p| (p.kind, p.size)).collect();
        assert_eq!(
            kinds,
            [
                (StorageKind::Photos, 30),
                (StorageKind::Videos, 1),
                (StorageKind::Small, 3)
            ]
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_link_goes_with_the_file_unless_it_was_the_last_one() {
        let dir = std::env::temp_dir().join(format!("crm-chat-storage-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let links = files_dir(&dir);
        std::fs::create_dir_all(&links).unwrap();
        let file = |name: &str| {
            let there = dir.join(name);
            std::fs::write(&there, "bytes").unwrap();
            there
        };
        // TDLib lost this one long ago: ours is the last.
        std::fs::write(links.join("7_1.bin"), "last").unwrap();
        let cleared = file("cleared");
        std::fs::hard_link(&cleared, links.join("7_2.bin")).unwrap();
        let timed = file("timed");
        std::fs::hard_link(&timed, links.join("-7_3.bin")).unwrap();
        let stays = file("stays");
        std::fs::hard_link(&stays, links.join("7_4.bin")).unwrap();
        let before = lone_links(&dir).into_iter().map(|(link, _)| link).collect();
        assert_eq!(linked_chats(&dir), HashSet::from([7, -7]));
        // The clearing.
        std::fs::remove_file(cleared).unwrap();
        std::fs::remove_file(timed).unwrap();
        drop_links(&dir, &before, &HashSet::from([(-7, 3)]));
        let left = |name: &str| links.join(name).exists();
        assert!(left("7_1.bin") && left("-7_3.bin") && left("7_4.bin"));
        assert!(!left("7_2.bin"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
