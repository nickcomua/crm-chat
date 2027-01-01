//! Media this client downloaded from a link in a message (a TikTok,
//! Instagram or YouTube link's play or download button; the downloader is
//! `crates/linkmedia`, in the desktop and Android shells).
//!
//! Kept with the message: a record `linked/{chat}_{message}.json` in the
//! account's directory (the `LinkMedia`), and its files beside kept
//! secret media (`kept.rs`) under negative file ids, so `file` and
//! `file_path` serve them like any message's file. History pages carry
//! the record as `Message::link_media`, the chat profile's Media and Music
//! tabs list its items (`profile.rs`), and a forward of the message sends
//! them as files of their own (`send_copies`).

use std::path::{Path, PathBuf};

use tdlib_rs::{enums, functions};

use crate::kept::kept_path;
use crate::media::{self, Staged, UPLOADS};
use crate::outbox;
use crate::rt::blocking;
use crm_chat_core::{ForwardHow, LinkMedia, Media, MediaKind, Message, SharedKind};

/// Telegram's longest caption for an account without Premium.
const CAPTION_LIMIT: usize = 1024;
/// Telegram's largest album.
const ALBUM_LIMIT: usize = 10;

/// A message whose link media the shell downloads (`Client::link_target`).
#[derive(Debug, Clone)]
pub struct Target {
    pub account_dir: PathBuf,
    pub chat: i64,
    pub message: i64,
}

impl Target {
    /// The `index`th file's negative id and where it goes.
    pub fn file(&self, index: usize) -> (i32, PathBuf) {
        (
            file_id(self.chat, self.message, index),
            file_path(&self.account_dir, self.chat, self.message, index),
        )
    }

    /// A scratch directory for the downloads in progress.
    pub fn staging(&self) -> PathBuf {
        directory(&self.account_dir).join(format!("{}_{}.part", self.chat, self.message))
    }

    /// Downloaded media already kept for this message.
    pub async fn kept(&self) -> Option<LinkMedia> {
        read(&self.account_dir, self.chat, self.message).await
    }
}

fn directory(account_dir: &Path) -> PathBuf {
    account_dir.join("linked")
}

fn record_path(account_dir: &Path, chat_id: i64, message_id: i64) -> PathBuf {
    directory(account_dir).join(format!("{chat_id}_{message_id}.json"))
}

/// A stable negative id for a link's `index`th file (FNV-1a over chat,
/// message and index, apart from `kept_file_id`'s by a leading tag).
pub fn file_id(chat_id: i64, message_id: i64, index: usize) -> i32 {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in b"link"
        .iter()
        .copied()
        .chain(chat_id.to_le_bytes())
        .chain(message_id.to_le_bytes())
        .chain((index as u64).to_le_bytes())
    {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    -i32::try_from(hash % 0x7fff_ffff).unwrap_or(0) - 1
}

/// Where a link's `index`th file goes: with the kept files.
pub fn file_path(account_dir: &Path, chat_id: i64, message_id: i64, index: usize) -> PathBuf {
    kept_path(account_dir, file_id(chat_id, message_id, index))
}

/// Saves a message's downloaded link media, once its files are in place.
pub async fn save(
    account_dir: &Path,
    chat_id: i64,
    message_id: i64,
    media: &LinkMedia,
) -> Result<(), String> {
    let json = serde_json::to_string(media).map_err(|_| "could not save the media".to_owned())?;
    let (dir, record) = (
        directory(account_dir),
        record_path(account_dir, chat_id, message_id),
    );
    let account = account_dir.to_owned();
    blocking(move || -> std::io::Result<()> {
        crm_chat_network::whole::make_inside(&account, &dir)?;
        std::fs::write(record, json)
    })
    .await
    .map_err(|_| "could not save the media".to_owned())
}

/// A message's downloaded link media, if there is any.
pub async fn read(account_dir: &Path, chat_id: i64, message_id: i64) -> Option<LinkMedia> {
    let path = record_path(account_dir, chat_id, message_id);
    let text = blocking(move || std::fs::read_to_string(path).ok()).await?;
    serde_json::from_str(&text).ok()
}

/// Every downloaded link media of a chat, by message id.
pub async fn all(account_dir: &Path, chat_id: i64) -> Vec<(i64, LinkMedia)> {
    let prefix = format!("{chat_id}_");
    let dir = directory(account_dir);
    let found = blocking(move || {
        std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter_map(|name| {
                let id = name.strip_prefix(&prefix)?.strip_suffix(".json")?;
                let id = id.parse::<i64>().ok()?;
                Some((id, std::fs::read_to_string(dir.join(&name)).ok()?))
            })
            .collect::<Vec<_>>()
    })
    .await;
    found
        .into_iter()
        .filter_map(|(id, text)| Some((id, serde_json::from_str(&text).ok()?)))
        .collect()
}

/// Puts a chat's downloaded link media on its messages in a page.
pub fn attach(page: &mut [Message], saved: &[(i64, LinkMedia)]) {
    if saved.is_empty() {
        return;
    }
    for message in page {
        let Ok(id) = message.id.parse::<i64>() else {
            continue;
        };
        if let Some((_, media)) = saved.iter().find(|(saved, _)| *saved == id) {
            message.link_media = Some(media.clone());
        }
    }
}

/// Whether a shared media tab lists an item: the Media tab photos and
/// videos, the Music tab tracks.
fn shows_in(item: MediaKind, kind: SharedKind) -> bool {
    match kind {
        SharedKind::Media => matches!(item, MediaKind::Photo | MediaKind::Video),
        SharedKind::Music => matches!(item, MediaKind::Audio),
        _ => false,
    }
}

/// How many of a downloaded link's items a shared media tab lists.
pub fn items_in(media: &LinkMedia, kind: SharedKind) -> usize {
    media
        .media
        .iter()
        .filter(|item| shows_in(item.kind, kind))
        .count()
}

/// The messages with downloaded link media that belong in a page of a
/// shared media tab, newest first: older than `from` (0 for the newest
/// page) and, unless the page is the last (`oldest` is None), newer than
/// the page's oldest message.
pub fn in_page(
    saved: &[(i64, LinkMedia)],
    kind: SharedKind,
    from: i64,
    oldest: Option<i64>,
) -> Vec<i64> {
    let mut ids: Vec<i64> = saved
        .iter()
        .filter(|(id, media)| {
            (from == 0 || *id < from)
                && oldest.is_none_or(|oldest| *id > oldest)
                && items_in(media, kind) > 0
        })
        .map(|(id, _)| *id)
        .collect();
    ids.sort_unstable_by(|a, b| b.cmp(a));
    ids
}

/// Sends a message's downloaded link media to a chat as files of its own.
/// Telegram cannot forward them (they are this client's), so forwarding
/// the message sends copies: photos and videos as albums (ten at most),
/// tracks after them. The message's text is the first one's caption, or
/// goes ahead as a forward when it is longer than a caption may be.
pub(crate) async fn send_copies(
    account_dir: &Path,
    from: i64,
    message_id: i64,
    link: &LinkMedia,
    to: i64,
    how: &ForwardHow,
    client_id: i32,
) -> Result<Vec<Message>, String> {
    let text = match functions::get_message(from, message_id, client_id).await {
        Ok(enums::Message::Message(message)) => match message.content {
            enums::MessageContent::MessageText(content) => content.text.text,
            _ => String::new(),
        },
        Err(_) => String::new(),
    };
    let mut sent = Vec::new();
    let mut caption = text.trim().to_owned();
    if how.hide_caption {
        caption.clear();
    }
    if caption.encode_utf16().count() > CAPTION_LIMIT {
        sent.extend(crate::actions::forward(from, vec![message_id], to, how, client_id).await?);
        caption.clear();
    }
    let (visual, other): (Vec<&Media>, Vec<&Media>) = link
        .media
        .iter()
        .partition(|item| shows_in(item.kind, SharedKind::Media));
    let groups = visual
        .chunks(ALBUM_LIMIT)
        .chain(other.chunks(ALBUM_LIMIT))
        .collect::<Vec<_>>();
    for (group_index, group) in groups.into_iter().enumerate() {
        let mut staged = Vec::with_capacity(group.len());
        for (index, item) in group.iter().enumerate() {
            let one = stage_copy(
                account_dir,
                item,
                link,
                group_index * ALBUM_LIMIT + index,
                std::mem::take(&mut caption),
            )
            .await;
            match one {
                Ok(one) => staged.push(one),
                Err(error) => {
                    for one in staged {
                        outbox::forget(one.dir).await;
                    }
                    return Err(error);
                }
            }
        }
        sent.extend(send_staged(to, staged, client_id).await?);
    }
    Ok(sent)
}

/// A name with an extension for its type, which Telegram's apps show.
fn with_extension(name: &str, mime: &str) -> String {
    if Path::new(name).extension().is_some() {
        return name.to_owned();
    }
    let extension = match mime {
        "video/mp4" => "mp4",
        "video/webm" | "audio/webm" => "webm",
        "audio/mp4" | "audio/m4a" | "audio/x-m4a" => "m4a",
        "audio/mpeg" => "mp3",
        "audio/ogg" => "ogg",
        "image/jpeg" => "jpg",
        "image/png" => "png",
        "image/webp" => "webp",
        "image/heic" => "heic",
        _ => "bin",
    };
    format!("{name}.{extension}")
}

/// Puts a copy of a kept file where uploads wait for TDLib (`media.rs`),
/// so the outbox sends it again or removes it like any upload.
async fn stage_copy(
    account_dir: &Path,
    item: &Media,
    link: &LinkMedia,
    index: usize,
    caption: String,
) -> Result<Staged, String> {
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let dir = account_dir.join(UPLOADS).join(format!("{unique}-{index}"));
    let file = media::safe_name(&with_extension(&item.name, &item.mime));
    let (source, made, target) = (
        kept_path(account_dir, item.file_id),
        dir.clone(),
        dir.join(&file),
    );
    let account = account_dir.to_owned();
    blocking(move || -> std::io::Result<()> {
        crm_chat_network::whole::make_inside(&account, &made)?;
        // A second name for the kept file where the disk allows, else a
        // copy: the kept file stays either way.
        let placed = std::fs::hard_link(&source, &target)
            .or_else(|_| std::fs::copy(&source, &target).map(drop));
        if placed.is_err() {
            let _ = std::fs::remove_dir_all(&made);
        }
        placed
    })
    .await
    .map_err(|_| "FILE_NOT_DOWNLOADED".to_owned())?;
    let track = matches!(item.kind, MediaKind::Audio);
    Ok(Staged {
        kind: item.kind,
        file,
        caption,
        width: item.width,
        height: item.height,
        duration: item.duration,
        self_destruct: None,
        spoiler: false,
        waveform: String::new(),
        thumbnail: None,
        dir,
        title: if track {
            link.title.clone()
        } else {
            String::new()
        },
        performer: if track {
            link.author.clone()
        } else {
            String::new()
        },
    })
}

/// Sends staged copies as one message, or as an album when several, and
/// notes them in the outbox.
async fn send_staged(to: i64, staged: Vec<Staged>, client_id: i32) -> Result<Vec<Message>, String> {
    let mut contents = Vec::with_capacity(staged.len());
    for one in &staged {
        contents.push(media::content(one, client_id).await);
    }
    let sent = if contents.len() == 1 {
        functions::send_message(to, None, None, None, contents.remove(0), client_id)
            .await
            .map(|enums::Message::Message(message)| vec![Some(message)])
    } else {
        functions::send_message_album(to, None, None, None, contents, client_id)
            .await
            .map(|enums::Messages::Messages(sent)| sent.messages)
    };
    let sent = match sent {
        Ok(sent) => sent,
        Err(error) => {
            for one in staged {
                outbox::forget(one.dir).await;
            }
            return Err(crate::public_error(error));
        }
    };
    let mut messages = Vec::with_capacity(sent.len());
    for (message, staged) in sent.into_iter().zip(staged) {
        let Some(message) = message else {
            outbox::forget(staged.dir).await;
            continue;
        };
        outbox::record(outbox::Entry {
            chat_id: to,
            message_id: message.id,
            staged,
            retries: 0,
            replaced: Vec::new(),
        })
        .await;
        messages.push(crate::message_from_td(message));
    }
    Ok(messages)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(kind: MediaKind) -> Media {
        Media {
            kind,
            file_id: -1,
            thumb_file_id: None,
            mini: None,
            width: 0,
            height: 0,
            duration: 0,
            name: String::new(),
            mime: String::new(),
            size: 0,
            caption: String::new(),
            secret: false,
            spoiler: false,
            destruct: None,
            kept: true,
            destroyed: false,
            waveform: Vec::new(),
            set_id: None,
            listened: false,
        }
    }

    fn link(kinds: &[MediaKind]) -> LinkMedia {
        LinkMedia {
            url: "https://youtube.com/shorts/x".into(),
            site: "youTube".into(),
            media: kinds.iter().copied().map(item).collect(),
            ..LinkMedia::default()
        }
    }

    #[test]
    fn the_media_tab_lists_photos_and_videos_and_music_tracks() {
        let slideshow = link(&[MediaKind::Photo, MediaKind::Photo, MediaKind::Audio]);
        assert_eq!(items_in(&slideshow, SharedKind::Media), 2);
        assert_eq!(items_in(&slideshow, SharedKind::Music), 1);
        assert_eq!(items_in(&slideshow, SharedKind::Links), 0);
        assert_eq!(items_in(&link(&[MediaKind::Video]), SharedKind::Music), 0);
    }

    #[test]
    fn a_page_gets_the_downloads_between_its_bounds() {
        let saved = vec![
            (10, link(&[MediaKind::Video])),
            (30, link(&[MediaKind::Video])),
            (50, link(&[MediaKind::Video])),
            (40, link(&[MediaKind::Audio])),
        ];
        // The newest page, down to its oldest message (25).
        assert_eq!(
            in_page(&saved, SharedKind::Media, 0, Some(25)),
            vec![50, 30]
        );
        // The next, older than 25, and the last: all that is left.
        assert_eq!(in_page(&saved, SharedKind::Media, 25, None), vec![10]);
        assert_eq!(in_page(&saved, SharedKind::Music, 0, None), vec![40]);
    }

    #[test]
    fn a_copy_is_named_with_its_type() {
        assert_eq!(with_extension("short.mp4", "video/mp4"), "short.mp4");
        assert_eq!(
            with_extension("Artist – Song", "audio/mp4"),
            "Artist – Song.m4a"
        );
        assert_eq!(with_extension("x", "application/x-unknown"), "x.bin");
    }

    #[tokio::test]
    async fn staging_copies_the_kept_file_and_names_the_track() {
        let account = std::env::temp_dir().join(format!("crm-chat-linked-{}", std::process::id()));
        let file_id = file_id(-100, 1 << 20, 0);
        let kept = kept_path(&account, file_id);
        std::fs::create_dir_all(kept.parent().unwrap()).unwrap();
        std::fs::write(&kept, b"track").unwrap();
        let track = Media {
            file_id,
            name: "Artist – Song".into(),
            mime: "audio/mp4".into(),
            duration: 30,
            ..item(MediaKind::Audio)
        };
        let link = LinkMedia {
            title: "Song".into(),
            author: "Artist".into(),
            media: vec![track.clone()],
            ..link(&[])
        };
        let staged = stage_copy(&account, &track, &link, 0, "look".into())
            .await
            .unwrap();
        assert_eq!(
            std::fs::read(staged.dir.join(&staged.file)).unwrap(),
            b"track"
        );
        assert!(staged.file.ends_with(".m4a"));
        assert_eq!(
            (staged.title.as_str(), staged.performer.as_str()),
            ("Song", "Artist")
        );
        assert_eq!(staged.caption, "look");
        assert!(staged.dir.starts_with(account.join(UPLOADS)));
        // The kept file stays when the copy goes.
        std::fs::remove_dir_all(&staged.dir).unwrap();
        assert!(kept.is_file());
        std::fs::remove_dir_all(&account).unwrap();
    }

    #[test]
    fn file_ids_are_negative_distinct_and_apart_from_kept_ones() {
        let ids: Vec<i32> = (0..8).map(|index| file_id(-100, 1 << 20, index)).collect();
        assert!(ids.iter().all(|id| *id < 0));
        let mut unique = ids.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), ids.len());
        assert_ne!(
            file_id(-100, 1 << 20, 0),
            crate::kept::kept_file_id(-100, 1 << 20)
        );
        assert_eq!(file_id(-100, 1 << 20, 3), ids[3]);
    }

    #[test]
    fn saved_media_goes_on_its_message() {
        let mut page = vec![
            Message {
                id: "1048576".into(),
                ..Message::default()
            },
            Message {
                id: "2097152".into(),
                ..Message::default()
            },
        ];
        let media = LinkMedia {
            url: "https://www.tiktok.com/@a/video/1".into(),
            site: "tikTok".into(),
            ..LinkMedia::default()
        };
        attach(&mut page, &[(2_097_152, media.clone())]);
        assert_eq!(page[0].link_media, None);
        assert_eq!(page[1].link_media, Some(media));
    }
}
