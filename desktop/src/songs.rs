//! The music library's needs of the shell (web/src/library.ts): what a music
//! link is called, the sound of a link `crates/linkmedia` can play, and, on
//! the desktop, the songs in a folder. The library itself, its songs too,
//! is kept by the page.
//!
//! Each command runs only when the person adds a link, plays one or chooses
//! a folder. A link's sound is played, not kept: its file goes once read.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use base64::Engine as _;
use crm_chat_linkmedia as linkmedia;
use serde::Serialize;
use tauri::ipc::Response;
use tauri::Manager;

use crate::linkmedia::{downloader, public};
use crate::on_heap;

/// The largest sound the page is handed.
const MAX_SONG: u64 = 256 * 1024 * 1024;

/// How deep, and how many songs, a chosen folder is read.
const MAX_DEPTH: usize = 6;
const MAX_FOLDER: usize = 2000;

#[derive(Debug, Serialize)]
pub(crate) struct Details {
    title: String,
    artist: String,
    /// Seconds, 0 when unknown.
    duration: f64,
    /// The cover's bytes, base64; "" without one.
    cover: String,
}

/// A music link's title, artist, length and cover, from its site's public
/// data.
#[tauri::command]
pub(crate) async fn song_link_details(
    app: tauri::AppHandle,
    url: String,
) -> Result<Details, String> {
    on_heap(async move {
        let client = downloader(&app)?;
        let details = client.song_details(&url).await.map_err(public)?;
        let cover = client.song_cover(&details).await;
        Ok(Details {
            title: details.title,
            artist: details.artist,
            duration: details.duration,
            cover: cover
                .map(|bytes| base64::engine::general_purpose::STANDARD.encode(bytes))
                .unwrap_or_default(),
        })
    })
    .await
}

/// The sound behind a link `link_media_sites` names (YouTube, YouTube
/// Music), to play now.
#[tauri::command]
pub(crate) async fn song_link_audio(
    app: tauri::AppHandle,
    url: String,
) -> Result<Response, String> {
    on_heap(async move {
        let client = downloader(&app)?;
        let mut media = client.resolve(&url).await.map_err(public)?;
        let index = media
            .items
            .iter()
            .position(|item| item.kind != linkmedia::ItemKind::Photo)
            .ok_or("There is nothing to play behind this link.")?;
        if media.items[index].size.is_some_and(|size| size > MAX_SONG) {
            return Err("This is too long to play here.".to_owned());
        }
        let dir = app
            .path()
            .app_cache_dir()
            .map_err(|error| error.to_string())?
            .join("songs")
            .join(unique());
        let read = async {
            let file = client
                .download_from(&url, &mut media, index, &dir, |_| {})
                .await
                .map_err(public)?;
            if file.size > MAX_SONG {
                return Err("This is too long to play here.".to_owned());
            }
            tokio::fs::read(&file.path)
                .await
                .map_err(|_| "could not read the song".to_owned())
        }
        .await;
        let _ = tokio::fs::remove_dir_all(&dir).await;
        Ok(Response::new(read?))
    })
    .await
}

fn unique() -> String {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default()
        .to_string()
}

/// The songs of the folder chosen last: the page reads them by their place
/// here, and names no path itself.
static FOLDER: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// Asks for a folder (the desktop's own dialog) and lists its songs' names;
/// none when the dialog is cancelled.
#[tauri::command]
pub(crate) async fn song_folder(app: tauri::AppHandle) -> Result<Vec<String>, String> {
    let Some(folder) = choose_folder(&app, "Add a folder of music", "Add").await? else {
        return Ok(Vec::new());
    };
    let songs = tauri::async_runtime::spawn_blocking(move || songs_in(&folder))
        .await
        .map_err(|error| error.to_string())?;
    let names = songs.iter().map(|path| name_of(path)).collect();
    *FOLDER.lock().unwrap_or_else(|error| error.into_inner()) = songs;
    Ok(names)
}

/// One song of the folder chosen last.
#[tauri::command]
pub(crate) async fn song_folder_file(index: usize) -> Result<Response, String> {
    let path = FOLDER
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .get(index)
        .cloned()
        .ok_or("no such song")?;
    let failed = |_| "could not read the song".to_owned();
    if tokio::fs::metadata(&path).await.map_err(failed)?.len() > MAX_SONG {
        return Err("too big".to_owned());
    }
    tokio::fs::read(&path)
        .await
        .map(Response::new)
        .map_err(failed)
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Whether the page's library takes it (`MUSIC` in web/src/songTags.ts).
fn is_song(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            [
                "mp3", "m4a", "m4b", "aac", "flac", "ogg", "oga", "opus", "wav",
            ]
            .contains(&extension.to_ascii_lowercase().as_str())
        })
}

/// A folder's songs and its folders', by path. Links to other places are
/// not followed.
fn songs_in(folder: &Path) -> Vec<PathBuf> {
    fn walk(folder: &Path, depth: usize, songs: &mut Vec<PathBuf>) {
        let mut entries: Vec<_> = std::fs::read_dir(folder)
            .into_iter()
            .flatten()
            .flatten()
            .collect();
        entries.sort_by_key(std::fs::DirEntry::file_name);
        for entry in entries {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if songs.len() >= MAX_FOLDER {
                return;
            }
            if kind.is_dir() && depth < MAX_DEPTH {
                walk(&entry.path(), depth + 1, songs);
            } else if kind.is_file() && is_song(&entry.path()) {
                songs.push(entry.path());
            }
        }
    }
    let mut songs = Vec::new();
    walk(folder, 0, &mut songs);
    songs
}

#[cfg(target_os = "linux")]
pub(crate) async fn choose_folder(
    app: &tauri::AppHandle,
    title: &'static str,
    accept: &'static str,
) -> Result<Option<PathBuf>, String> {
    use gtk::prelude::*;

    let (send, receive) = tokio::sync::oneshot::channel();
    let window = app.get_webview_window("main");
    app.run_on_main_thread(move || {
        let parent = window.and_then(|window| window.gtk_window().ok());
        let dialog = gtk::FileChooserNative::new(
            Some(title),
            parent.as_ref(),
            gtk::FileChooserAction::SelectFolder,
            Some(accept),
            Some("Cancel"),
        );
        let chosen = (dialog.run() == gtk::ResponseType::Accept)
            .then(|| dialog.filename())
            .flatten();
        let _ = send.send(chosen);
    })
    .map_err(|error| error.to_string())?;
    receive.await.map_err(|error| error.to_string())
}

/// A phone's folders are reached through its file picker, song by song.
#[cfg(not(target_os = "linux"))]
pub(crate) async fn choose_folder(
    _app: &tauri::AppHandle,
    _title: &'static str,
    _accept: &'static str,
) -> Result<Option<PathBuf>, String> {
    Err("Folders can be chosen in the desktop app only.".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_gives_its_songs_and_nothing_else() {
        let root = std::env::temp_dir().join(format!("crm-chat-songs-{}", unique()));
        std::fs::create_dir_all(root.join("b")).unwrap();
        for name in ["c.MP3", "a.flac", "notes.txt", "b/d.opus", "mp3"] {
            std::fs::write(root.join(name), b"x").unwrap();
        }
        std::os::unix::fs::symlink("/etc", root.join("etc")).unwrap();
        let names: Vec<_> = songs_in(&root).iter().map(|path| name_of(path)).collect();
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(names, ["a.flac", "d.opus", "c.MP3"]);
        assert!(songs_in(&root).is_empty());
    }
}
