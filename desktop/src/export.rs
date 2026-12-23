//! Saving one chat to files: a folder with `messages.html` to read,
//! `messages.json` for other programs, and the chat's media in `files/`.
//! For any network: it asks the network's trait for the same pages and files
//! the chat itself shows, one page after another and without hurry.
//!
//! Only the chat asked for is written, only where the person chose: on Linux
//! in a folder of the folder dialog, on Android first in the app's cache,
//! from where `FolderSave.kt` copies it to the folder picked there.
//!
//! Left out on purpose: self-destructing media nobody opened yet. Loading it
//! would open it, and tell the sender. The page of messages says so there.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crm_chat_core::{Media, MediaKind, Message};
use crm_chat_network::Network;
use serde::Serialize;

use crate::files;

/// Between two pages, so that a long chat is no burst of requests.
const PAUSE: Duration = Duration::from_millis(400);

/// How far the running export is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Progress {
    messages: usize,
    files: usize,
    /// Files that could not be loaded; the messages name them.
    missing: usize,
}

/// The one export that runs: how far it is, and whether to stop.
#[derive(Default)]
struct Running {
    progress: Progress,
    stopped: bool,
}

static RUNNING: Mutex<Option<Running>> = Mutex::new(None);

fn running<T>(with: impl FnOnce(&mut Option<Running>) -> T) -> T {
    with(
        &mut RUNNING
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    )
}

/// Ends the running export's entry however it ends.
struct Entry;

impl Entry {
    fn begin() -> Result<Self, String> {
        running(|running| {
            if running.is_some() {
                return Err("Another chat is being saved.".to_owned());
            }
            *running = Some(Running::default());
            Ok(Self)
        })
    }
}

impl Drop for Entry {
    fn drop(&mut self) {
        running(|running| *running = None);
    }
}

/// Tells how far it is; false: the person stopped it.
fn go_on(progress: &Progress) -> bool {
    running(|running| {
        running.as_mut().is_none_or(|running| {
            running.progress = progress.clone();
            !running.stopped
        })
    })
}

fn failed(error: impl std::fmt::Display) -> String {
    format!("The chat could not be saved: {error}")
}

/// `2026-01-31 09:05`, UTC.
fn moment(date: i32) -> String {
    time::OffsetDateTime::from_unix_timestamp(i64::from(date)).map_or_else(
        |_| String::new(),
        |at| {
            format!(
                "{:04}-{:02}-{:02} {:02}:{:02}",
                at.year(),
                u8::from(at.month()),
                at.day(),
                at.hour(),
                at.minute()
            )
        },
    )
}

fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            character => out.push(character),
        }
    }
    out
}

/// A name in a link: every byte but the plainest as `%xx`.
fn linked(name: &str) -> String {
    let mut out = String::new();
    for byte in name.bytes() {
        if byte.is_ascii_alphanumeric() || b".-_".contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn extension(media: &Media) -> &'static str {
    match media.mime.as_str() {
        "image/jpeg" => "jpg",
        "image/png" => "png",
        "image/webp" => "webp",
        "image/gif" => "gif",
        "video/mp4" => "mp4",
        "video/webm" => "webm",
        "audio/ogg" => "ogg",
        "audio/mpeg" => "mp3",
        "audio/mp4" => "m4a",
        "application/x-tgsticker" => "tgs",
        _ => match media.kind {
            MediaKind::Photo => "jpg",
            MediaKind::Video | MediaKind::VideoNote | MediaKind::Animation => "mp4",
            MediaKind::Voice => "ogg",
            _ => "bin",
        },
    }
}

/// The file's name in `files/`: the message's id keeps two apart.
fn file_name(message: &Message, media: &Media) -> String {
    let own = if media.name.contains('.') && media.kind == MediaKind::Document {
        media.name.clone()
    } else {
        format!("file.{}", extension(media))
    };
    files::safe_name(&format!("{}-{own}", message.id))
}

/// Whether loading it tells nobody anything.
fn may_load(media: &Media) -> bool {
    media.kept || (!media.secret && media.destruct.is_none())
}

const HEAD: &str = "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\
<meta name=\"viewport\" content=\"width=device-width\">\n<style>\n\
body{font:16px/1.4 system-ui,sans-serif;max-width:46rem;margin:1rem auto;padding:0 1rem;\
color:#222;background:#eef1f4}\n\
article{background:#fff;border-radius:.8rem;padding:.6rem .9rem;margin:.5rem 0;width:fit-content;\
max-width:85%;overflow-wrap:anywhere}\n\
article.mine{background:#dff1fb;margin-left:auto}\n\
header{font-weight:600}footer,.note{color:#667;font-size:.8rem}\n\
p{margin:.2rem 0;white-space:pre-wrap}img,video{max-width:100%;border-radius:.5rem}\n\
blockquote{margin:.2rem 0;padding-left:.6rem;border-left:3px solid #9bc;color:#556}\n\
@media(prefers-color-scheme:dark){body{color:#eee;background:#14181b}article{background:#23292e}\
article.mine{background:#1d4356}}\n</style>\n";

fn media_html(media: &Media, saved: Option<&str>) -> String {
    let Some(name) = saved else {
        let why = if may_load(media) {
            "This file is not here."
        } else {
            "Self-destructing media that was not opened: not saved, as opening it tells the sender."
        };
        return format!("<p class=\"note\">{why}</p>\n");
    };
    let link = format!("files/{}", linked(name));
    match media.kind {
        MediaKind::Photo => {
            format!("<a href=\"{link}\"><img src=\"{link}\" alt=\"Photo\" loading=\"lazy\"></a>\n")
        }
        MediaKind::Sticker if media.mime.starts_with("image/") => {
            format!("<img src=\"{link}\" alt=\"Sticker\" loading=\"lazy\" width=\"160\">\n")
        }
        MediaKind::Video | MediaKind::VideoNote | MediaKind::Animation => {
            format!("<video src=\"{link}\" controls preload=\"none\"></video>\n")
        }
        MediaKind::Voice | MediaKind::Audio => {
            format!("<audio src=\"{link}\" controls preload=\"none\"></audio>\n")
        }
        _ => {
            let shown = if media.name.is_empty() {
                name
            } else {
                &media.name
            };
            format!("<p><a href=\"{link}\">{}</a></p>\n", escaped(shown))
        }
    }
}

fn message_html(message: &Message, saved: Option<&str>) -> String {
    let mut html = format!(
        "<article{}>\n",
        if message.outgoing {
            " class=\"mine\""
        } else {
            ""
        }
    );
    if let Some(sender) = message
        .sender
        .as_ref()
        .filter(|sender| !sender.name.is_empty())
    {
        html.push_str(&format!("<header>{}</header>\n", escaped(&sender.name)));
    }
    if let Some(forward) = &message.forward {
        html.push_str(&format!(
            "<p class=\"note\">Forwarded from {}</p>\n",
            escaped(&forward.from)
        ));
    }
    if let Some(reply) = message
        .reply
        .as_ref()
        .filter(|reply| !reply.text.is_empty())
    {
        html.push_str(&format!(
            "<blockquote>{}</blockquote>\n",
            escaped(&reply.text)
        ));
    }
    if let Some(media) = &message.media {
        html.push_str(&media_html(media, saved));
    }
    let caption = message
        .media
        .as_ref()
        .map_or("", |media| media.caption.as_str());
    let own = Some(message.text.as_str()).filter(|text| *text != caption);
    for text in own
        .into_iter()
        .chain([caption])
        .filter(|text| !text.is_empty())
    {
        html.push_str(&format!("<p>{}</p>\n", escaped(text)));
    }
    if let Some(poll) = &message.poll {
        for option in &poll.options {
            html.push_str(&format!("<p>– {}</p>\n", escaped(&option.text)));
        }
    }
    let mut notes = vec![moment(message.date)];
    if message.edited {
        notes.push("edited".into());
    }
    if message.deleted {
        notes.push("deleted, kept on this device".into());
    }
    notes.extend(
        message
            .reactions
            .iter()
            .map(|reaction| format!("{} {}", escaped(&reaction.emoji), reaction.count)),
    );
    html.push_str(&format!(
        "<footer>{}</footer>\n</article>\n",
        notes.join(" · ")
    ));
    html
}

/// What a message is written as in `messages.json`.
#[derive(Serialize)]
struct Line<'a> {
    #[serde(flatten)]
    message: &'a Message,
    /// Its file under `files/`.
    #[serde(skip_serializing_if = "Option::is_none")]
    saved: Option<&'a str>,
}

/// One chat, to be written into `folder`, a new folder of its own.
pub(crate) struct Wanted<'a> {
    pub(crate) id: &'a str,
    pub(crate) chat_id: &'a str,
    pub(crate) title: &'a str,
    pub(crate) media: bool,
}

/// Writes the chat into `folder`; `None` when the person stopped it (what
/// was written so far is then deleted by the caller).
async fn write(
    network: &dyn Network,
    wanted: &Wanted<'_>,
    folder: &Path,
    go_on: &(dyn Fn(&Progress) -> bool + Send + Sync),
    pause: Duration,
) -> Result<Option<Progress>, String> {
    let kept = folder.join("files");
    let parts = folder.join(".parts");
    std::fs::create_dir_all(&parts).map_err(failed)?;
    if wanted.media {
        std::fs::create_dir_all(&kept).map_err(failed)?;
    }
    let mut progress = Progress::default();
    let mut before: Option<String> = None;
    let mut pages = 0usize;
    // The network answers the newest page first, so each is put by, and the
    // files are written from the last one back.
    loop {
        let page = network
            .messages(wanted.id, wanted.chat_id, before.as_deref())
            .await
            .map_err(|error| failed(error.to_string()))?;
        let first = page.first().map(|message| message.id.clone());
        // The end: nothing more, or a page that goes no further back.
        if first.is_none() || first == before {
            break;
        }
        let mut html = Vec::with_capacity(page.len());
        let mut lines = Vec::with_capacity(page.len());
        // Still on its way, or refused: not in the chat.
        for message in page.iter().filter(|message| message.sending.is_none()) {
            let mut saved = None;
            if let Some(media) = message.media.as_ref().filter(|_| wanted.media) {
                if may_load(media) {
                    let name = file_name(message, media);
                    let copied = match network.file_path(wanted.id, media.file_id).await {
                        Ok(path) => std::fs::copy(path, kept.join(&name)).is_ok(),
                        Err(_) => false,
                    };
                    if copied {
                        progress.files += 1;
                        saved = Some(name);
                    } else {
                        progress.missing += 1;
                    }
                }
            }
            progress.messages += 1;
            html.push(message_html(message, saved.as_deref()));
            lines.push(
                serde_json::to_string(&Line {
                    message,
                    saved: saved.as_deref(),
                })
                .map_err(failed)?,
            );
            if !go_on(&progress) {
                return Ok(None);
            }
        }
        std::fs::write(parts.join(format!("{pages}.html")), html.concat()).map_err(failed)?;
        std::fs::write(parts.join(format!("{pages}.json")), lines.join(",\n")).map_err(failed)?;
        pages += 1;
        before = first;
        tokio::time::sleep(pause).await;
    }
    let part = |number: usize, kind: &str| std::fs::read(parts.join(format!("{number}.{kind}")));
    let assembled = || -> std::io::Result<()> {
        let mut html = std::fs::File::create(folder.join("messages.html"))?;
        write!(
            html,
            "{HEAD}<title>{title}</title></head><body>\n<h1>{title}</h1>\n\
             <p class=\"note\">{count} messages. Times are UTC.</p>\n",
            title = escaped(wanted.title),
            count = progress.messages,
        )?;
        let mut json = std::fs::File::create(folder.join("messages.json"))?;
        write!(
            json,
            "{{\"title\":{},\"messages\":[\n",
            serde_json::to_string(wanted.title)?
        )?;
        let mut any = false;
        for number in (0..pages).rev() {
            html.write_all(&part(number, "html")?)?;
            let lines = part(number, "json")?;
            if !lines.is_empty() {
                if any {
                    json.write_all(b",\n")?;
                }
                json.write_all(&lines)?;
                any = true;
            }
        }
        html.write_all(b"</body></html>\n")?;
        json.write_all(b"\n]}\n")?;
        html.sync_all()?;
        json.sync_all()?;
        std::fs::remove_dir_all(&parts)
    };
    assembled().map_err(failed)?;
    Ok(Some(progress))
}

/// A new folder for the chat in `parent`; one already there stays as it is.
fn new_folder(parent: &Path, title: &str) -> std::io::Result<PathBuf> {
    let name = files::safe_name(title);
    let mut number = 0;
    loop {
        let folder = parent.join(if number == 0 {
            name.clone()
        } else {
            format!("{name} ({number})")
        });
        match std::fs::create_dir(&folder) {
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists && number < 1000 => {
                number += 1;
            }
            Err(error) => return Err(error),
            Ok(()) => return Ok(folder),
        }
    }
}

fn network_named(app: &tauri::AppHandle, name: &str) -> Result<Arc<dyn Network>, String> {
    if let Some(network) = crate::dispatch::registry(app).and_then(|registry| registry.get(name)) {
        return Ok(Arc::clone(network));
    }
    #[cfg(not(feature = "mock-network"))]
    if name == "telegram" {
        return Ok(Arc::new(crm_chat_telegram::Telegram::new(
            crate::client(app)?,
            0,
            "",
        )));
    }
    Err("This network's chats cannot be saved.".to_owned())
}

/// Where the export goes: the folder the person picks; on a phone the app's
/// cache, from which the page has it copied out (`FolderSave.kt`).
async fn destination(app: &tauri::AppHandle) -> Result<Option<PathBuf>, String> {
    #[cfg(feature = "mock-network")]
    if let Some(folder) = std::env::var_os("CRM_CHAT_EXPORT_FOLDER") {
        // The scenarios' own: no dialog of the system's can be driven.
        return Ok(Some(folder.into()));
    }
    #[cfg(target_os = "android")]
    {
        use tauri::Manager;
        let folder = app.path().app_cache_dir().map_err(failed)?.join("export");
        // What an earlier one left behind.
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).map_err(failed)?;
        return Ok(Some(folder));
    }
    #[cfg(not(target_os = "android"))]
    crate::songs::choose_folder(app, "Save the chat in a folder", "Save here").await
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Exported {
    #[serde(flatten)]
    progress: Progress,
    folder: String,
}

/// Saves a chat; `None` when the person picked no folder or stopped it.
#[tauri::command]
pub(crate) async fn export_chat(
    app: tauri::AppHandle,
    network: String,
    id: String,
    chat_id: String,
    title: String,
    media: bool,
) -> Result<Option<Exported>, String> {
    let entry = Entry::begin()?;
    let from = network_named(&app, &network)?;
    let Some(parent) = destination(&app).await? else {
        return Ok(None);
    };
    let folder = new_folder(&parent, &title).map_err(failed)?;
    let wanted = Wanted {
        id: &id,
        chat_id: &chat_id,
        title: &title,
        media,
    };
    let done = crate::on_heap(write(from.as_ref(), &wanted, &folder, &go_on, PAUSE)).await;
    drop(entry);
    if let Ok(Some(progress)) = done {
        return Ok(Some(Exported {
            progress,
            folder: folder.to_string_lossy().into_owned(),
        }));
    }
    // Only what this export wrote: the folder is new.
    let _ = std::fs::remove_dir_all(&folder);
    done.map(|_| None)
}

/// How far the running export is; `None`: none runs.
#[tauri::command]
pub(crate) fn export_progress() -> Option<Progress> {
    running(|running| running.as_ref().map(|running| running.progress.clone()))
}

#[tauri::command]
pub(crate) fn stop_export() {
    running(|running| {
        if let Some(running) = running {
            running.stopped = true;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(id: &str, text: &str) -> Message {
        Message {
            id: id.into(),
            text: text.into(),
            date: 1_767_225_600,
            ..Message::default()
        }
    }

    fn photo(secret: bool, kept: bool) -> Media {
        serde_json::from_value(serde_json::json!({
            "kind": "photo", "fileId": 1, "width": 1, "height": 1, "duration": 0,
            "name": "", "mime": "image/jpeg", "size": 1, "caption": "a <b>",
            "secret": secret, "spoiler": false, "kept": kept,
        }))
        .expect("media")
    }

    #[test]
    fn nothing_a_message_says_is_markup() {
        let html = message_html(&text("1", "<script>alert(\"&\")</script>"), None);
        assert!(html.contains("&lt;script&gt;alert(&quot;&amp;&quot;)&lt;/script&gt;"));
        assert!(!html.contains("<script"));
        assert!(html.contains("2026-01-01 00:00"));
        assert_eq!(linked("a b\"/ü.jpg"), "a%20b%22%2F%C3%BC.jpg");
    }

    #[test]
    fn unopened_self_destructing_media_is_left_alone() {
        assert!(!may_load(&photo(true, false)));
        assert!(may_load(&photo(true, true)));
        assert!(may_load(&photo(false, false)));
        assert!(media_html(&photo(true, false), None).contains("not opened"));
    }

    #[tokio::test]
    async fn a_chat_is_written_oldest_first_with_its_files() {
        use crm_chat_mock_network::{MockNetwork, A};
        let root = std::env::temp_dir().join(format!("crm-chat-export-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let network = MockNetwork::new(root.join("mock"));
        network.restore().await.expect("restored");
        for number in 0..130 {
            network
                .send_message(
                    A,
                    "a:b",
                    &format!("text {number}"),
                    None,
                    &crm_chat_core::SendOptions::default(),
                )
                .await
                .expect("sent");
        }
        // The mock takes what was sent as its events are read.
        let sent = async {
            let mut first = true;
            loop {
                network.updates(A, first).await.expect("events");
                first = false;
                let newest = network.messages(A, "a:b", None).await.expect("a page");
                if newest.iter().all(|message| message.sending.is_none()) {
                    break;
                }
            }
        };
        tokio::time::timeout(Duration::from_secs(60), sent)
            .await
            .expect("all sent");
        let folder = new_folder(&root, "B / b").expect("a folder");
        assert_ne!(new_folder(&root, "B / b").expect("another"), folder);
        let wanted = Wanted {
            id: A,
            chat_id: "a:b",
            title: "B <b>",
            media: true,
        };
        let done = write(&network, &wanted, &folder, &|_| true, Duration::ZERO)
            .await
            .expect("written")
            .expect("not stopped");
        assert!(done.messages >= 130, "{done:?}");
        let html = std::fs::read_to_string(folder.join("messages.html")).unwrap();
        assert!(html.contains("<h1>B &lt;b&gt;</h1>"));
        assert!(html.find("text 0<").unwrap() < html.find("text 129<").unwrap());
        let json: serde_json::Value =
            serde_json::from_slice(&std::fs::read(folder.join("messages.json")).unwrap()).unwrap();
        assert_eq!(json["messages"].as_array().unwrap().len(), done.messages);
        assert!(!folder.join(".parts").exists());
        let stopped = write(&network, &wanted, &folder, &|_| false, Duration::ZERO).await;
        assert_eq!(stopped, Ok(None));
        let _ = std::fs::remove_dir_all(&root);
    }
}
