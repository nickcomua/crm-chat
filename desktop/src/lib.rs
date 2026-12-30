// The networks' futures end up here, whatsapp-rust's downloads the deepest:
// the compiler needs more than the default limit to prove them `Send`.
#![recursion_limit = "256"]

use std::future::Future;
use std::pin::Pin;

use crm_chat_core::{Contact, LivePoint, LiveShare, NewLocation};
use tauri::Manager;

#[cfg(desktop)]
mod app_lock;
#[cfg_attr(target_os = "android", allow(dead_code))]
mod background;
#[cfg(target_os = "linux")]
mod bus;
mod contract;
mod crash;
mod discord;
mod dispatch;
mod export;
mod files;
mod google_check;
mod instagram;
mod instagram_login;
mod kit_networks;
mod language;
mod later;
mod linkmedia;
#[cfg(desktop)]
mod notifying;
// The Android service's calls; its rules are tested everywhere.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
mod live_share;
#[cfg(target_os = "linux")]
mod login_browser;
mod login_window;
#[cfg(desktop)]
mod logs;
#[cfg(target_os = "linux")]
mod media_server;
#[cfg(target_os = "linux")]
mod media_stream;
mod messenger;
mod messenger_login;
#[cfg(feature = "mock-network")]
mod mock;
mod networks;
mod notifier;
#[cfg(target_os = "linux")]
mod opened;
mod paste_login;
mod push;
mod share;
mod songs;
mod speech;
mod tiktok;
mod tiktok_login;
mod trait_login;
#[cfg(target_os = "linux")]
mod webgl;
mod whatsapp;

/// A command's work as a heap future.
///
/// In release builds Tauri builds an async command's future on the thread
/// that received the call and moves it by value into the task it spawns. On
/// Android that thread is the WebView's JavaBridge thread, whose stack is
/// small: `telegram_restore`'s future (about 165 KB with Tauri's wrapper)
/// overflowed it at startup. Boxed, a command's own future holds only its
/// arguments and a pointer; the work is built when the task first runs, on
/// the async runtime.
pub(crate) fn on_heap<'a, F: Future + Send + 'a>(
    work: F,
) -> Pin<Box<dyn Future<Output = F::Output> + Send + 'a>> {
    Box::pin(work)
}

/// The process's one Telegram client. TDLib runs one receive loop per
/// process, so the Tauri commands and Android's push service (`push.rs`),
/// which may run before any window, share it.
static TELEGRAM: std::sync::Mutex<Option<std::sync::Arc<crm_chat_telegram::Client>>> =
    std::sync::Mutex::new(None);

/// The Telegram client, opened on `root` (the app data directory's `tdlib`)
/// if it is not open yet.
fn telegram_at(
    root: std::path::PathBuf,
) -> Result<std::sync::Arc<crm_chat_telegram::Client>, String> {
    #[cfg(feature = "mock-network")]
    mock::no_real_network::<()>()?;
    let mut guard = TELEGRAM.lock().expect("telegram state");
    if let Some(client) = guard.as_ref() {
        return Ok(std::sync::Arc::clone(client));
    }
    let kept = root.parent().map(dispatch::kept_ghost);
    let client = std::sync::Arc::new(crm_chat_telegram::Client::open(root)?);
    if let Some(rules) = kept {
        client.ghosts().keep(rules);
    }
    // The Android app shows notifications (`push.rs`).
    if cfg!(target_os = "android") {
        client.enable_push();
    }
    *guard = Some(std::sync::Arc::clone(&client));
    Ok(client)
}

/// The Telegram client if this process has opened it.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
fn telegram_open() -> Option<std::sync::Arc<crm_chat_telegram::Client>> {
    TELEGRAM.lock().expect("telegram state").clone()
}

fn client(app: &tauri::AppHandle) -> Result<std::sync::Arc<crm_chat_telegram::Client>, String> {
    let root = app
        .path()
        .app_data_dir()
        .map_err(|_| "could not resolve the desktop data directory".to_owned())?
        .join("tdlib");
    telegram_at(root)
}

fn parse_api_id(value: &str) -> Result<i32, String> {
    value.parse().map_err(|_| "API_ID_INVALID".to_owned())
}

#[tauri::command]
async fn telegram_begin_login(
    app: tauri::AppHandle,
    id: String,
    phone: String,
    qr: bool,
    api_id: String,
    api_hash: String,
) -> Result<crm_chat_telegram::AuthStep, String> {
    on_heap(async move {
        let client = client(&app)?;
        let api_id = parse_api_id(&api_id)?;
        let step = if qr {
            client.begin_qr(&id, api_id, &api_hash).await
        } else {
            client.begin_phone(&id, api_id, &api_hash, &phone).await
        };
        client.renew_login(&id, step).await
    })
    .await
}

#[tauri::command]
async fn telegram_submit_code(
    app: tauri::AppHandle,
    id: String,
    code: String,
) -> Result<crm_chat_telegram::AuthStep, String> {
    on_heap(async move {
        let client = client(&app)?;
        let step = client.submit_code(&id, &code).await;
        client.renew_login(&id, step).await
    })
    .await
}

#[tauri::command]
async fn telegram_submit_email(
    app: tauri::AppHandle,
    id: String,
    address: String,
) -> Result<crm_chat_telegram::AuthStep, String> {
    on_heap(async move {
        let client = client(&app)?;
        let step = client.submit_email(&id, &address).await;
        client.renew_login(&id, step).await
    })
    .await
}

#[tauri::command]
async fn telegram_submit_password(
    app: tauri::AppHandle,
    id: String,
    password: String,
) -> Result<crm_chat_telegram::AuthStep, String> {
    on_heap(async move {
        let client = client(&app)?;
        let step = client.submit_password(&id, &password).await;
        client.renew_login(&id, step).await
    })
    .await
}

#[tauri::command]
async fn telegram_clone_wanted(
    app: tauri::AppHandle,
    id: String,
    api_id: String,
) -> Result<bool, String> {
    on_heap(async move {
        let api_id = parse_api_id(&api_id)?;
        Ok(client(&app)?.session_application(&id).await? != api_id)
    })
    .await
}

#[tauri::command]
async fn telegram_clone_login(
    app: tauri::AppHandle,
    id: String,
    api_id: String,
    api_hash: String,
) -> Result<crm_chat_telegram::AuthStep, String> {
    on_heap(async move {
        let api_id = parse_api_id(&api_id)?;
        client(&app)?.clone_login(&id, api_id, &api_hash).await
    })
    .await
}

#[tauri::command]
async fn telegram_clone_password(
    app: tauri::AppHandle,
    id: String,
    password: String,
) -> Result<crm_chat_telegram::AuthStep, String> {
    on_heap(async move { client(&app)?.clone_password(&id, &password).await }).await
}

#[tauri::command]
async fn telegram_clone_cancel(app: tauri::AppHandle, id: String) -> Result<(), String> {
    on_heap(async move { client(&app)?.clone_cancel(&id).await }).await
}

#[tauri::command]
async fn telegram_poll(
    app: tauri::AppHandle,
    id: String,
) -> Result<crm_chat_telegram::AuthStep, String> {
    on_heap(async move {
        let client = client(&app)?;
        let step = client.poll(&id).await;
        client.renew_login(&id, step).await
    })
    .await
}

#[tauri::command]
async fn telegram_load_account(
    app: tauri::AppHandle,
    id: String,
) -> Result<crm_chat_telegram::Account, String> {
    on_heap(async move { client(&app)?.load_account(&id).await }).await
}

#[tauri::command]
async fn telegram_messages(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    before: Option<String>,
) -> Result<Vec<crm_chat_telegram::Message>, String> {
    on_heap(async move {
        client(&app)?
            .messages(&id, &chat_id, before.as_deref())
            .await
    })
    .await
}

#[tauri::command]
async fn telegram_send_message(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    text: String,
    reply_to: Option<String>,
    options: Option<crm_chat_telegram::SendOptions>,
) -> Result<crm_chat_telegram::Message, String> {
    on_heap(async move {
        client(&app)?
            .send_message_with(
                &id,
                &chat_id,
                &text,
                reply_to.as_deref(),
                &options.unwrap_or_default(),
            )
            .await
    })
    .await
}

/// Votes in a poll; no options takes the vote back.
#[tauri::command]
async fn telegram_vote(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    message_id: String,
    option_ids: Vec<i32>,
) -> Result<(), String> {
    on_heap(async move {
        client(&app)?
            .vote(&id, &chat_id, &message_id, &option_ids)
            .await
    })
    .await
}

#[tauri::command]
async fn telegram_stop_poll(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    message_id: String,
) -> Result<(), String> {
    on_heap(async move { client(&app)?.stop_poll(&id, &chat_id, &message_id).await }).await
}

#[tauri::command]
async fn telegram_send_poll(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    poll: crm_chat_telegram::NewPoll,
    options: Option<crm_chat_telegram::SendOptions>,
) -> Result<crm_chat_telegram::Message, String> {
    on_heap(async move {
        client(&app)?
            .send_poll(&id, &chat_id, &poll, &options.unwrap_or_default())
            .await
    })
    .await
}

// Locations, live locations and contacts (crates/telegram's `places.rs`).

#[tauri::command]
async fn telegram_send_location(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    location: NewLocation,
    options: Option<crm_chat_telegram::SendOptions>,
) -> Result<crm_chat_telegram::Message, String> {
    on_heap(async move {
        let options = options.unwrap_or_default();
        client(&app)?
            .send_location(&id, &chat_id, &location, &options)
            .await
    })
    .await
}

#[tauri::command]
async fn telegram_start_live_location(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    point: LivePoint,
    seconds: i32,
) -> Result<crm_chat_telegram::Message, String> {
    on_heap(async move {
        client(&app)?
            .start_live_location(&id, &chat_id, &point, seconds)
            .await
    })
    .await
}

#[tauri::command]
async fn telegram_move_live_location(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    message_id: String,
    point: LivePoint,
) -> Result<(), String> {
    on_heap(async move {
        client(&app)?
            .move_live_location(&id, &chat_id, &message_id, &point)
            .await
    })
    .await
}

#[tauri::command]
async fn telegram_stop_live_location(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    message_id: String,
) -> Result<(), String> {
    on_heap(async move {
        client(&app)?
            .stop_live_location(&id, &chat_id, &message_id)
            .await
    })
    .await
}

#[tauri::command]
async fn telegram_live_shares(app: tauri::AppHandle, id: String) -> Result<Vec<LiveShare>, String> {
    on_heap(async move { client(&app)?.live_shares(&id).await }).await
}

#[tauri::command]
async fn telegram_send_contact(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    contact: Contact,
    options: Option<crm_chat_telegram::SendOptions>,
) -> Result<crm_chat_telegram::Message, String> {
    on_heap(async move {
        let options = options.unwrap_or_default();
        client(&app)?
            .send_contact(&id, &chat_id, &contact, &options)
            .await
    })
    .await
}

#[tauri::command]
async fn telegram_contacts(app: tauri::AppHandle, id: String) -> Result<Vec<Contact>, String> {
    on_heap(async move { client(&app)?.contacts(&id).await }).await
}

#[tauri::command]
async fn telegram_contact_chat(
    app: tauri::AppHandle,
    id: String,
    contact: Contact,
) -> Result<Option<crm_chat_telegram::ChatPreview>, String> {
    on_heap(async move { client(&app)?.contact_chat(&id, &contact).await }).await
}

/// The chat's scheduled messages, in the order they go out.
#[tauri::command]
async fn telegram_scheduled_messages(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
) -> Result<Vec<crm_chat_telegram::Message>, String> {
    on_heap(async move { client(&app)?.scheduled_messages(&id, &chat_id).await }).await
}

/// Moves a scheduled message to another time; none sends it now.
#[tauri::command]
async fn telegram_reschedule(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    message_id: String,
    schedule: Option<crm_chat_telegram::Schedule>,
) -> Result<(), String> {
    on_heap(async move {
        client(&app)?
            .reschedule(&id, &chat_id, &message_id, schedule)
            .await
    })
    .await
}

#[tauri::command]
async fn telegram_set_draft(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    text: String,
) -> Result<(), String> {
    on_heap(async move { client(&app)?.set_draft(&id, &chat_id, &text).await }).await
}

#[tauri::command]
async fn telegram_updates(
    app: tauri::AppHandle,
    id: String,
    first: Option<bool>,
) -> Result<Vec<crm_chat_telegram::LiveEvent>, String> {
    on_heap(async move { client(&app)?.updates(&id, first == Some(true)).await }).await
}

/// Where a file is on disk, downloading it first if needed. The Android
/// app copies it to Downloads from there (MainActivity's `CrmAndroid`).
#[tauri::command]
async fn telegram_file_path(
    app: tauri::AppHandle,
    id: String,
    file_id: i32,
) -> Result<String, String> {
    on_heap(async move { client(&app)?.file_path(&id, file_id).await }).await
}

/// The Downloads folder: the desktop's own (XDG's user-dirs on Linux), or
/// `~/Downloads` where none is set.
pub(crate) fn downloads(app: &tauri::AppHandle) -> Result<std::path::PathBuf, String> {
    let path = app.path();
    path.download_dir()
        .or_else(|_| path.home_dir().map(|home| home.join("Downloads")))
        .map_err(|_| "Could not find the Downloads folder.".to_owned())
}

/// Saves a file to Downloads, as Telegram Desktop does, whatever its size:
/// TDLib downloads it first if needed, then its copy on disk is copied
/// there under a free name ("name (1).ext"). Returns where it went,
/// "Downloads/name". (The Android app saves through MainActivity's bridge.)
#[tauri::command]
async fn telegram_save_file(
    app: tauri::AppHandle,
    id: String,
    file_id: i32,
    name: String,
) -> Result<String, String> {
    on_heap(async move {
        let source = client(&app)?.file_path(&id, file_id).await?;
        save_to_downloads(&app, source, name).await
    })
    .await
}

/// Saves words of the page's own as a file (the contacts, `web/src/
/// contactShared.ts`) to Downloads; answers where it went. On Android only
/// Kotlin can write there, so it answers a file of the app's own to copy,
/// which goes once the page asks again with no `text`.
#[tauri::command]
async fn save_text(
    app: tauri::AppHandle,
    text: Option<String>,
    name: String,
) -> Result<String, String> {
    let folder = app
        .path()
        .app_cache_dir()
        .map_err(|_| "Could not save the file.".to_owned())?
        .join("save-text");
    let own = folder.join(files::safe_name(&name));
    let forget = |own: std::path::PathBuf| async move {
        let _ = tauri::async_runtime::spawn_blocking(move || std::fs::remove_file(own)).await;
    };
    let Some(text) = text else {
        forget(own).await;
        return Ok(String::new());
    };
    let path = own.clone();
    tauri::async_runtime::spawn_blocking(move || {
        std::fs::create_dir_all(&folder)?;
        std::fs::write(&path, text)
    })
    .await
    .map_err(|_| "Could not save the file.".to_owned())?
    .map_err(|error| format!("Could not save the file: {error}"))?;
    let source = own.to_string_lossy().into_owned();
    if cfg!(target_os = "android") {
        return Ok(source);
    }
    let saved = save_to_downloads(&app, source, name).await;
    forget(own).await;
    saved
}

/// Copies the file at `source` to the Downloads folder as `name`.
async fn save_to_downloads(
    app: &tauri::AppHandle,
    source: String,
    name: String,
) -> Result<String, String> {
    let folder = downloads(app)?;
    let saved = tauri::async_runtime::spawn_blocking(move || {
        files::save_copy(std::path::Path::new(&source), &folder, &name)
    })
    .await
    .map_err(|_| "Could not save the file.".to_owned())?
    .map_err(|error| format!("Could not save the file: {error}"))?;
    Ok(files::shown(&saved))
}

/// Where the client's copy of a file is on disk, downloaded first if needed.
async fn file_on_disk(app: &tauri::AppHandle, wanted: &files::Wanted) -> Result<String, String> {
    if let Some(path) = discord::file_path_if_owned(&wanted.account, wanted.file_id).await {
        return path;
    }
    let registry = dispatch::registry(app);
    if let Some(registry) = registry {
        if let Some(path) = registry.file_path(&wanted.account, wanted.file_id).await {
            return path;
        }
    }
    if let Some(network) = registry.and_then(|registry| registry.get("telegram")) {
        // Telegram's commands on the trait (the test build's mock): its
        // file_path, as the page's other calls for the account go there.
        return network
            .file_path(&wanted.account, wanted.file_id)
            .await
            .map_err(|error| error.to_string());
    }
    client(app)?
        .file_path(&wanted.account, wanted.file_id)
        .await
}

/// Where the page plays a video or audio file from, the file's name to be
/// added, once it is downloaded: only in the Linux app, and only for a file
/// its web view would not play from the page's own bytes (media_server.rs).
#[tauri::command]
async fn media_server(
    app: tauri::AppHandle,
    id: String,
    file_id: i32,
) -> Result<Option<String>, String> {
    #[cfg(target_os = "linux")]
    return on_heap(async move {
        let Some(address) = tauri::Manager::try_state::<media_server::Address>(&app) else {
            return Ok(None);
        };
        let wanted = files::Wanted {
            account: id,
            file_id,
            mime: String::new(),
        };
        let path = file_on_disk(&app, &wanted).await?;
        let size = tokio::fs::metadata(path)
            .await
            .map_err(|error| error.to_string())?
            .len();
        Ok(media_server::serves(size).then(|| address.0.clone()))
    })
    .await;
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (app, id, file_id);
        Ok(None)
    }
}

/// A file's first bytes, base64: what it is when its type and name do not
/// say (`web/src/playable.ts`). Of the client's copy, downloaded first.
#[tauri::command]
async fn file_head(app: tauri::AppHandle, id: String, file_id: i32) -> Result<String, String> {
    on_heap(async move {
        let wanted = files::Wanted {
            account: id,
            file_id,
            mime: String::new(),
        };
        let path = file_on_disk(&app, &wanted).await?;
        tauri::async_runtime::spawn_blocking(move || files::head(std::path::Path::new(&path)))
            .await
            .map_err(|error| error.to_string())?
            .map_err(|error| error.to_string())
    })
    .await
}

/// The network an account is on, if it brings files a piece at a time.
#[cfg(any(target_os = "linux", target_os = "android"))]
async fn streaming_network(
    app: &tauri::AppHandle,
    account: &str,
) -> Option<std::sync::Arc<dyn crm_chat_network::Network>> {
    if let Some(registry) = dispatch::registry(app) {
        for network in registry.all() {
            if network.connection(account).await.is_ok() {
                return network
                    .streaming()
                    .is_some()
                    .then(|| std::sync::Arc::clone(network));
            }
        }
        if registry.get("telegram").is_some() {
            return None;
        }
    }
    let client = client(app).ok()?;
    let telegram = crm_chat_telegram::Telegram::new(client, 0, "");
    crm_chat_network::Network::connection(&telegram, account)
        .await
        .ok()?;
    Some(std::sync::Arc::new(telegram))
}

/// Where the page plays a video from while it downloads, the file's name to
/// be added, on a network that brings files a piece at a time: the Linux
/// app's own server (media_stream.rs), the Android app's `tdfile:` protocol
/// (`files::coming`). The rest play once they are here.
#[tauri::command]
async fn media_stream(app: tauri::AppHandle, id: String) -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        let address = tauri::Manager::try_state::<media_server::Address>(&app)?;
        streaming_network(&app, &id).await?;
        Some(format!("{}/{}", address.0, files::STREAMED))
    }
    #[cfg(target_os = "android")]
    {
        streaming_network(&app, &id).await?;
        Some(format!(
            "http://{}.localhost/{}",
            files::SCHEME,
            files::STREAMED
        ))
    }
    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    {
        let _ = (app, id);
        None
    }
}

/// A `tdfile:` request (files.rs): TDLib's copy of a file too big for the
/// page's byte limit, downloaded first if needed, served a range at a time
/// so a video plays without the page holding it.
async fn file_response(
    app: tauri::AppHandle,
    request: tauri::http::Request<Vec<u8>>,
) -> tauri::http::Response<Vec<u8>> {
    let range = request
        .headers()
        .get(tauri::http::header::RANGE)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let asked = request.uri().path();
    // What the Android app made of a file its web view cannot play.
    #[cfg(target_os = "android")]
    if let Some(name) = files::made(asked) {
        let Ok(cache) = app.path().app_cache_dir() else {
            return files::status(tauri::http::StatusCode::NOT_FOUND);
        };
        let path = cache.join(files::MADE_FOLDER).join(name);
        let range = range.unwrap_or_else(|| "bytes=0-".to_owned());
        return tauri::async_runtime::spawn_blocking(move || {
            files::response(&path, Some(&range), "video/mp4")
        })
        .await
        .unwrap_or_else(|_| files::status(tauri::http::StatusCode::INTERNAL_SERVER_ERROR));
    }
    let streamed = files::streamed(asked);
    // Without a range the whole file is wanted (to save it, not to play it).
    #[cfg(target_os = "android")]
    if let (Some(wanted), Some(range)) = (&streamed, &range) {
        let Some(network) = streaming_network(&app, &wanted.account).await else {
            return files::status(tauri::http::StatusCode::NOT_FOUND);
        };
        return files::coming(range, &wanted.mime, |offset, length| {
            let network = std::sync::Arc::clone(&network);
            async move {
                network
                    .streaming()?
                    .file_piece(&wanted.account, wanted.file_id, offset, length)
                    .await
                    .ok()
                    .map(|piece| (piece.bytes, piece.total))
            }
        })
        .await;
    }
    let Some(wanted) = streamed.or_else(|| files::wanted(asked)) else {
        return files::status(tauri::http::StatusCode::BAD_REQUEST);
    };
    let Ok(path) = file_on_disk(&app, &wanted).await else {
        return files::status(tauri::http::StatusCode::NOT_FOUND);
    };
    tauri::async_runtime::spawn_blocking(move || {
        files::response(std::path::Path::new(&path), range.as_deref(), &wanted.mime)
    })
    .await
    .unwrap_or_else(|_| files::status(tauri::http::StatusCode::INTERNAL_SERVER_ERROR))
}

#[tauri::command]
async fn telegram_file(app: tauri::AppHandle, id: String, file_id: i32) -> Result<String, String> {
    on_heap(async move { client(&app)?.file(&id, file_id).await }).await
}

#[tauri::command]
async fn telegram_send_media(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    upload: crm_chat_telegram::Upload,
) -> Result<crm_chat_telegram::Message, String> {
    on_heap(async move { client(&app)?.send_media(&id, &chat_id, upload).await }).await
}

/// One piece of a file the page streams before sending it (base64 `data`
/// at `offset`; a new part when `part` is absent). On Android a whole big
/// file in one call killed the WebView's renderer. Returns the part's name.
#[tauri::command]
async fn telegram_upload_part(
    app: tauri::AppHandle,
    id: String,
    part: Option<String>,
    offset: u64,
    data: String,
) -> Result<String, String> {
    on_heap(async move {
        client(&app)?
            .upload_part(&id, part.as_deref(), offset, &data)
            .await
    })
    .await
}

#[tauri::command]
async fn telegram_upload_abort(
    app: tauri::AppHandle,
    id: String,
    part: String,
) -> Result<(), String> {
    on_heap(async move { client(&app)?.upload_abort(&id, &part).await }).await
}

#[tauri::command]
async fn telegram_keep(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    message_id: String,
) -> Result<crm_chat_telegram::Message, String> {
    on_heap(async move { client(&app)?.keep(&id, &chat_id, &message_id).await }).await
}

#[tauri::command]
async fn telegram_open_secret(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    message_id: String,
) -> Result<crm_chat_telegram::Message, String> {
    on_heap(async move { client(&app)?.open_secret(&id, &chat_id, &message_id).await }).await
}

#[tauri::command]
async fn telegram_saved_messages(
    app: tauri::AppHandle,
    id: String,
) -> Result<crm_chat_telegram::Chat, String> {
    on_heap(async move { client(&app)?.saved_messages(&id).await }).await
}

#[tauri::command]
async fn telegram_presence(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
) -> Result<crm_chat_telegram::Presence, String> {
    on_heap(async move { client(&app)?.presence(&id, &chat_id).await }).await
}

#[tauri::command]
async fn telegram_resend(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    message_ids: Vec<String>,
) -> Result<(), String> {
    on_heap(async move { client(&app)?.resend(&id, &chat_id, &message_ids).await }).await
}

#[tauri::command]
async fn telegram_delete_messages(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    message_ids: Vec<String>,
    revoke: Option<bool>,
) -> Result<(), String> {
    on_heap(async move {
        // A failed send given up is deleted for everyone.
        client(&app)?
            .delete_messages(&id, &chat_id, &message_ids, revoke != Some(false))
            .await
    })
    .await
}

#[tauri::command]
async fn telegram_send_album(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    uploads: Vec<crm_chat_telegram::Upload>,
) -> Result<Vec<crm_chat_telegram::Message>, String> {
    on_heap(async move { client(&app)?.send_album(&id, &chat_id, uploads).await }).await
}

#[tauri::command]
async fn telegram_edit_message(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    message_id: String,
    text: String,
) -> Result<crm_chat_telegram::Message, String> {
    on_heap(async move {
        client(&app)?
            .edit_message(&id, &chat_id, &message_id, &text)
            .await
    })
    .await
}

#[tauri::command]
async fn telegram_forward_messages(
    app: tauri::AppHandle,
    id: String,
    from_chat_id: String,
    message_ids: Vec<String>,
    to_chat_id: String,
) -> Result<Vec<crm_chat_telegram::Message>, String> {
    on_heap(async move {
        client(&app)?
            .forward_messages(&id, &from_chat_id, &message_ids, &to_chat_id)
            .await
    })
    .await
}

#[tauri::command]
async fn telegram_react(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    message_id: String,
    emoji: String,
    add: bool,
) -> Result<(), String> {
    on_heap(async move {
        client(&app)?
            .react(&id, &chat_id, &message_id, &emoji, add)
            .await
    })
    .await
}

#[tauri::command]
async fn telegram_message_actions(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    message_id: String,
) -> Result<crm_chat_telegram::MessageActions, String> {
    on_heap(async move {
        client(&app)?
            .message_actions(&id, &chat_id, &message_id)
            .await
    })
    .await
}

#[tauri::command]
async fn telegram_translate(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    message_id: String,
    language: String,
) -> Result<crm_chat_telegram::Translation, String> {
    on_heap(async move {
        client(&app)?
            .translate(&id, &chat_id, &message_id, &language)
            .await
    })
    .await
}

/// "typing…", "recording a voice message…", or `Cancel` (typing.rs).
#[tauri::command]
async fn telegram_chat_action(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    action: crm_chat_telegram::Activity,
) -> Result<(), String> {
    on_heap(async move { client(&app)?.chat_action(&id, &chat_id, action).await }).await
}

/// What a link to a chat opens (join.rs).
#[tauri::command]
async fn telegram_open_link(
    app: tauri::AppHandle,
    id: String,
    url: String,
) -> Result<crm_chat_telegram::LinkTarget, String> {
    on_heap(async move { client(&app)?.open_link(&id, &url).await }).await
}

#[tauri::command]
async fn telegram_membership(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
) -> Result<crm_chat_telegram::Membership, String> {
    on_heap(async move { client(&app)?.membership(&id, &chat_id).await }).await
}

#[tauri::command]
async fn telegram_join_chat(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
) -> Result<crm_chat_telegram::Joined, String> {
    on_heap(async move { client(&app)?.join_chat(&id, &chat_id).await }).await
}

#[tauri::command]
async fn telegram_join_by_invite(
    app: tauri::AppHandle,
    id: String,
    link: String,
) -> Result<crm_chat_telegram::Joined, String> {
    on_heap(async move { client(&app)?.join_by_invite(&id, &link).await }).await
}

#[tauri::command]
async fn telegram_set_online(
    app: tauri::AppHandle,
    id: String,
    online: bool,
) -> Result<(), String> {
    on_heap(async move { client(&app)?.set_online(&id, online).await }).await
}

/// Opens a link from a message in the desktop's own browser, mail or phone
/// app. Only web, mail and phone links: the page cannot run anything else.
/// (The Android app opens links through its bridge, MainActivity.kt.)
#[tauri::command]
async fn open_link(url: String) -> Result<(), String> {
    let lower = url.to_ascii_lowercase();
    if !["https://", "http://", "mailto:", "tel:"]
        .iter()
        .any(|scheme| lower.starts_with(scheme))
    {
        return Err("not a web, mail or phone link".into());
    }
    open_outside(&url).map_err(|_| "could not open the link".to_owned())
}

/// Hands a link or a file to the desktop's own app for it.
fn open_outside(what: &str) -> std::io::Result<()> {
    #[cfg(target_os = "macos")]
    let opener = "open";
    #[cfg(not(target_os = "macos"))]
    let opener = "xdg-open";
    let mut child = std::process::Command::new(opener).arg(what).spawn()?;
    // Reaped when it exits, so it leaves no zombie behind.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

/// Opens a sound or video the page has no player for in the desktop's own
/// app for it, the client's copy itself. Nothing but those: the page cannot
/// run a file. (The Android app does it through its bridge.)
#[tauri::command]
async fn open_file(app: tauri::AppHandle, id: String, file_id: i32) -> Result<(), String> {
    on_heap(async move {
        let wanted = files::Wanted {
            account: id,
            file_id,
            mime: String::new(),
        };
        let path = file_on_disk(&app, &wanted).await?;
        if !files::is_media(std::path::Path::new(&path)) {
            return Err("not a sound or video".into());
        }
        open_outside(&path).map_err(|_| "could not open the file".to_owned())
    })
    .await
}

#[tauri::command]
async fn telegram_open_content(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    message_id: String,
) -> Result<(), String> {
    on_heap(async move { client(&app)?.open_content(&id, &chat_id, &message_id).await }).await
}

#[tauri::command]
async fn telegram_shared_media(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    kind: crm_chat_telegram::SharedKind,
    from: Option<String>,
    topic: Option<String>,
) -> Result<crm_chat_telegram::SharedPage, String> {
    on_heap(async move {
        client(&app)?
            .shared_media(&id, &chat_id, kind, from.as_deref(), topic.as_deref())
            .await
    })
    .await
}

#[tauri::command]
async fn telegram_shared_counts(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    topic: Option<String>,
) -> Result<Vec<crm_chat_telegram::SharedCount>, String> {
    on_heap(async move {
        client(&app)?
            .shared_counts(&id, &chat_id, topic.as_deref())
            .await
    })
    .await
}

#[tauri::command]
async fn telegram_saved_topics(
    app: tauri::AppHandle,
    id: String,
) -> Result<Vec<crm_chat_telegram::SavedTopic>, String> {
    on_heap(async move { client(&app)?.saved_topics(&id).await }).await
}

#[tauri::command]
async fn telegram_saved_topic_messages(
    app: tauri::AppHandle,
    id: String,
    topic: String,
    from: Option<String>,
) -> Result<crm_chat_telegram::SharedPage, String> {
    on_heap(async move {
        client(&app)?
            .saved_topic_messages(&id, &topic, from.as_deref())
            .await
    })
    .await
}

#[tauri::command]
async fn telegram_chat_profile(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
) -> Result<crm_chat_telegram::ChatProfile, String> {
    on_heap(async move { client(&app)?.chat_profile(&id, &chat_id).await }).await
}

#[tauri::command]
async fn telegram_custom_emoji(
    app: tauri::AppHandle,
    id: String,
    ids: Vec<String>,
) -> Result<Vec<crm_chat_telegram::CustomEmoji>, String> {
    on_heap(async move { client(&app)?.custom_emoji(&id, &ids).await }).await
}

#[tauri::command]
async fn telegram_network_changed(app: tauri::AppHandle, id: String) -> Result<(), String> {
    on_heap(async move { client(&app)?.network_changed(&id).await }).await
}

#[tauri::command]
async fn telegram_pinned_message(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
) -> Result<Option<crm_chat_telegram::Message>, String> {
    on_heap(async move { client(&app)?.pinned_message(&id, &chat_id).await }).await
}

#[tauri::command]
async fn telegram_set_message_pinned(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    message_id: String,
    pinned: bool,
) -> Result<(), String> {
    on_heap(async move {
        client(&app)?
            .set_message_pinned(&id, &chat_id, &message_id, pinned)
            .await
    })
    .await
}

#[tauri::command]
async fn telegram_set_pinned(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    pinned: bool,
    archived: bool,
) -> Result<(), String> {
    on_heap(async move {
        client(&app)?
            .set_pinned(&id, &chat_id, pinned, archived)
            .await
    })
    .await
}

#[tauri::command]
async fn telegram_set_archived(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    archived: bool,
) -> Result<(), String> {
    on_heap(async move { client(&app)?.set_archived(&id, &chat_id, archived).await }).await
}

#[tauri::command]
async fn telegram_set_muted(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    muted: bool,
) -> Result<(), String> {
    on_heap(async move { client(&app)?.set_muted(&id, &chat_id, muted).await }).await
}

#[tauri::command]
async fn telegram_delete_chat(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    revoke: bool,
) -> Result<(), String> {
    on_heap(async move { client(&app)?.delete_chat(&id, &chat_id, revoke).await }).await
}

#[tauri::command]
async fn telegram_set_auto_delete(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    seconds: i32,
) -> Result<(), String> {
    on_heap(async move { client(&app)?.set_auto_delete(&id, &chat_id, seconds).await }).await
}

#[tauri::command]
async fn telegram_set_chat_read(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    read: bool,
) -> Result<(), String> {
    on_heap(async move { client(&app)?.set_chat_read(&id, &chat_id, read).await }).await
}

#[tauri::command]
async fn telegram_search_chats(
    app: tauri::AppHandle,
    id: String,
    query: String,
) -> Result<Vec<crm_chat_telegram::FoundChat>, String> {
    on_heap(async move { client(&app)?.search_chats(&id, &query).await }).await
}

#[tauri::command]
async fn telegram_search_messages(
    app: tauri::AppHandle,
    id: String,
    query: String,
) -> Result<Vec<crm_chat_telegram::FoundMessage>, String> {
    on_heap(async move { client(&app)?.search_messages(&id, &query).await }).await
}

#[tauri::command]
async fn telegram_search_chat_messages(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    query: String,
    sender: Option<String>,
) -> Result<Vec<crm_chat_telegram::Message>, String> {
    on_heap(async move {
        client(&app)?
            .search_chat_from(&id, &chat_id, &query, sender.as_deref())
            .await
    })
    .await
}

#[tauri::command]
async fn telegram_chat_members(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    query: String,
) -> Result<Vec<crm_chat_telegram::Sender>, String> {
    on_heap(async move { client(&app)?.chat_members(&id, &chat_id, &query).await }).await
}

#[tauri::command]
async fn telegram_message_details(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    message_id: String,
) -> Result<crm_chat_telegram::MessageDetails, String> {
    on_heap(async move {
        client(&app)?
            .message_details(&id, &chat_id, &message_id)
            .await
    })
    .await
}

#[tauri::command]
async fn telegram_deleted_messages(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
) -> Result<Vec<crm_chat_telegram::Message>, String> {
    on_heap(async move { client(&app)?.deleted_messages(&id, &chat_id).await }).await
}

#[tauri::command]
async fn telegram_clear_deleted(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
) -> Result<usize, String> {
    on_heap(async move { client(&app)?.clear_deleted(&id, &chat_id).await }).await
}

#[tauri::command]
async fn telegram_messages_around(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    message_id: String,
) -> Result<Vec<crm_chat_telegram::Message>, String> {
    on_heap(async move {
        client(&app)?
            .messages_around(&id, &chat_id, &message_id)
            .await
    })
    .await
}

#[tauri::command]
async fn telegram_messages_after(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    after: String,
) -> Result<Vec<crm_chat_telegram::Message>, String> {
    on_heap(async move { client(&app)?.messages_after(&id, &chat_id, &after).await }).await
}

#[tauri::command]
async fn telegram_forum_topics(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    next: Option<String>,
) -> Result<crm_chat_telegram::TopicPage, String> {
    on_heap(async move {
        client(&app)?
            .forum_topics(&id, &chat_id, next.as_deref())
            .await
    })
    .await
}

#[tauri::command]
async fn telegram_forum_topic(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    topic_id: i32,
) -> Result<crm_chat_telegram::ForumTopic, String> {
    on_heap(async move { client(&app)?.forum_topic(&id, &chat_id, topic_id).await }).await
}

#[tauri::command]
async fn telegram_comment_thread(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    message_id: String,
) -> Result<crm_chat_telegram::CommentThread, String> {
    on_heap(async move {
        client(&app)?
            .comment_thread(&id, &chat_id, &message_id)
            .await
    })
    .await
}

#[tauri::command]
async fn telegram_first_message(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
) -> Result<Option<String>, String> {
    on_heap(async move { client(&app)?.first_message(&id, &chat_id).await }).await
}

#[tauri::command]
async fn telegram_cancel_first_message(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
) -> Result<(), String> {
    on_heap(async move { client(&app)?.cancel_first_message(&id, &chat_id).await }).await
}

#[tauri::command]
async fn telegram_background_download(
    app: tauri::AppHandle,
    id: String,
    on: bool,
) -> Result<(), String> {
    on_heap(async move { client(&app)?.set_background_download(&id, on).await }).await
}

/// Where a tap on a forward's "Forwarded from" goes.
#[tauri::command]
async fn telegram_forward_target(
    app: tauri::AppHandle,
    id: String,
    forward: crm_chat_telegram::Forward,
) -> Result<crm_chat_telegram::ForwardTarget, String> {
    on_heap(async move { client(&app)?.forward_target(&id, &forward).await }).await
}

#[tauri::command]
async fn telegram_sticker_packs(
    app: tauri::AppHandle,
    id: String,
) -> Result<Vec<crm_chat_telegram::StickerPack>, String> {
    on_heap(async move { client(&app)?.sticker_packs(&id).await }).await
}

#[tauri::command]
async fn telegram_sticker_pack(
    app: tauri::AppHandle,
    id: String,
    set_id: String,
) -> Result<crm_chat_telegram::StickerPack, String> {
    on_heap(async move { client(&app)?.sticker_pack(&id, &set_id).await }).await
}

#[tauri::command]
async fn telegram_recent_stickers(
    app: tauri::AppHandle,
    id: String,
) -> Result<Vec<crm_chat_telegram::StickerItem>, String> {
    on_heap(async move { client(&app)?.recent_stickers(&id).await }).await
}

#[tauri::command]
async fn telegram_search_stickers(
    app: tauri::AppHandle,
    id: String,
    query: String,
) -> Result<Vec<crm_chat_telegram::StickerItem>, String> {
    on_heap(async move { client(&app)?.search_stickers(&id, &query).await }).await
}

#[tauri::command]
async fn telegram_set_sticker_pack_installed(
    app: tauri::AppHandle,
    id: String,
    set_id: String,
    installed: bool,
) -> Result<(), String> {
    on_heap(async move {
        client(&app)?
            .set_sticker_pack_installed(&id, &set_id, installed)
            .await
    })
    .await
}

#[tauri::command]
async fn telegram_send_sticker(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    sticker: crm_chat_telegram::StickerItem,
    reply_to: Option<String>,
    options: Option<crm_chat_core::SendOptions>,
) -> Result<crm_chat_telegram::Message, String> {
    on_heap(async move {
        client(&app)?
            .send_sticker(
                &id,
                &chat_id,
                sticker,
                reply_to.as_deref(),
                &options.unwrap_or_default(),
            )
            .await
    })
    .await
}

#[tauri::command]
async fn telegram_mark_read(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    message_ids: Vec<String>,
) -> Result<(), String> {
    on_heap(async move { client(&app)?.mark_read(&id, &chat_id, &message_ids).await }).await
}

#[tauri::command]
async fn telegram_chat_previews(
    app: tauri::AppHandle,
    id: String,
) -> Result<Vec<crm_chat_telegram::ChatPreview>, String> {
    on_heap(async move { client(&app)?.chat_previews(&id).await }).await
}

#[tauri::command]
async fn telegram_logout(app: tauri::AppHandle, id: String) -> Result<(), String> {
    on_heap(async move { client(&app)?.logout(&id).await }).await
}

#[tauri::command]
async fn telegram_restore(
    app: tauri::AppHandle,
    api_id: String,
    api_hash: String,
) -> Result<Vec<crm_chat_telegram::Account>, String> {
    on_heap(async move {
        let client = client(&app)?;
        client.restore(parse_api_id(&api_id)?, &api_hash).await
    })
    .await
}

/// Whether the app's window may go to `url`: only its own page (tauri://
/// on the desktop, http://tauri.localhost on Android, the dev server in a
/// debug build) and local documents. A link from a message opens in the
/// system's browser (`open_link`); were one to navigate the window itself,
/// it would leave the app and reach a host other than Telegram's.
fn stays_local(url: &tauri::Url) -> bool {
    matches!(url.scheme(), "tauri" | "blob" | "data" | "about")
        || url.host_str() == Some("tauri.localhost")
        || (cfg!(debug_assertions) && url.host_str() == Some("127.0.0.1"))
}

/// What the menu says this build is (web/src/build.ts). The Nix package's
/// wrapper sets CRM_CHAT_BUILD, so a new commit re-wraps the app instead of
/// rebuilding it. Only the app's own page gets it, not the login windows'
/// sites.
fn build_stamp() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    let plugin = tauri::plugin::Builder::<tauri::Wry>::new("build-stamp");
    match std::env::var("CRM_CHAT_BUILD") {
        Ok(stamp) if !stamp.is_empty() => plugin
            .js_init_script(format!(
                "if (location.protocol === 'tauri:' || location.hostname === 'tauri.localhost') \
                 {{ globalThis.crmChatBuild = {}; }}",
                serde_json::Value::String(stamp)
            ))
            .build(),
        _ => plugin.build(),
    }
}

/// The app's configuration and page (`tauri.conf.json`).
fn context() -> tauri::Context {
    #[cfg_attr(not(feature = "mock-network"), expect(unused_mut))]
    let mut context = tauri::generate_context!();
    #[cfg(feature = "mock-network")]
    {
        mock::choose_page(&mut context);
        mock::choose_site(&mut context);
    }
    context
}

/// The app's data directory before there is an app to ask, as Tauri has it.
#[cfg(target_os = "linux")]
fn data_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("XDG_DATA_HOME")
        .map(std::path::PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| {
            std::env::var_os("HOME").map(|home| std::path::PathBuf::from(home).join(".local/share"))
        })
        .map(|data| data.join("app.crmchat.desktop"))
}

/// The microphone and the camera, for voice and video messages: WebKitGTK
/// refuses a page both unless the app says otherwise (a browser would ask).
/// The app's own page, which the main window never leaves, uses them when
/// the person records; a network's login page has no use for them.
#[cfg(target_os = "linux")]
fn devices(
    window: &str,
    kind: tauri::webview::PermissionKind,
) -> tauri::webview::PermissionResponse {
    use tauri::webview::{PermissionKind, PermissionResponse};
    match kind {
        PermissionKind::Microphone | PermissionKind::Camera if window == "main" => {
            PermissionResponse::Allow
        }
        _ => PermissionResponse::Default,
    }
}

#[cfg(target_os = "linux")]
#[doc(hidden)]
pub use google_check::self_test as google_self_test;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // One app per data directory: a second start shows the first one.
    // The files either is started with wait for the page (opened.rs).
    #[cfg(target_os = "linux")]
    {
        let files = opened::arguments(
            std::env::args_os()
                .skip(1)
                .filter_map(|arg| arg.into_string().ok()),
            &std::env::current_dir().unwrap_or_default(),
        );
        if let Some(data) = data_dir() {
            if !tauri::async_runtime::block_on(bus::alone(&data, &files)) {
                return;
            }
            crash::start(&data);
        }
        opened::add(files);
    }
    #[cfg(desktop)]
    logs::start();
    let builder = tauri::Builder::default();
    #[cfg(target_os = "linux")]
    let builder = builder.on_permission_request(|webview, kind| devices(webview.label(), kind));
    #[cfg(feature = "mock-network")]
    let builder = builder.plugin(mock::first_script());
    builder
        .plugin(
            tauri::plugin::Builder::<tauri::Wry>::new("stay-local")
                .on_navigation(|webview, url| {
                    // Android's login windows hold themselves to their sites
                    // (LoginPlugin.kt).
                    #[cfg(desktop)]
                    for login in [
                        &messenger_login::LOGIN,
                        &instagram_login::LOGIN,
                        &tiktok_login::LOGIN,
                    ]
                    .into_iter()
                    .chain(trait_login::PAGES)
                    .chain([&google_check::PAGE, &google_check::FOR_PERSON])
                    {
                        if login.owns(webview.label()) {
                            return login.loads(url);
                        }
                    }
                    let _ = webview;
                    stays_local(url)
                })
                .build(),
        )
        .plugin(build_stamp())
        .plugin(login_window::plugin())
        // The networks on the trait may be called from the window
        // (dispatch.rs).
        .setup(|app| {
            if let Ok(data) = app.path().app_data_dir() {
                crash::start(&data);
                language::start(&data);
            }
            google_check::start(app.handle());
            dispatch::allow(app.handle())?;
            #[cfg(target_os = "linux")]
            {
                webgl::guard(app);
                bus::serve(app.handle());
                media_server::start(app.handle());
            }
            tauri::async_runtime::spawn(later::send_due(app.handle().clone()));
            #[cfg(desktop)]
            {
                background::start(app.handle());
                app_lock::start(app.handle());
                tauri::async_runtime::spawn(later::watch(app.handle().clone()));
            }
            Ok(())
        })
        .register_asynchronous_uri_scheme_protocol(files::SCHEME, |context, request, responder| {
            let app = context.app_handle().clone();
            tauri::async_runtime::spawn(async move {
                responder.respond(file_response(app, request).await);
            });
        })
        // Each network's commands go to its client (networks.rs); these are
        // Telegram's and the shell's own.
        .invoke_handler(networks::handler(Box::new(tauri::generate_handler![
            networks::networks,
            dispatch::network_capabilities,
            telegram_begin_login,
            telegram_submit_code,
            telegram_submit_email,
            telegram_submit_password,
            telegram_clone_wanted,
            telegram_clone_login,
            telegram_clone_password,
            telegram_clone_cancel,
            telegram_poll,
            telegram_load_account,
            telegram_chat_previews,
            telegram_messages,
            telegram_send_message,
            telegram_vote,
            telegram_stop_poll,
            telegram_send_poll,
            telegram_send_location,
            telegram_start_live_location,
            telegram_move_live_location,
            telegram_stop_live_location,
            telegram_live_shares,
            telegram_send_contact,
            telegram_contacts,
            telegram_contact_chat,
            telegram_scheduled_messages,
            telegram_reschedule,
            telegram_set_draft,
            telegram_updates,
            telegram_file,
            telegram_send_media,
            telegram_upload_part,
            telegram_upload_abort,
            telegram_keep,
            later::later,
            later::later_change,
            later::take_notified_chat,
            background::desktop_settings,
            background::set_desktop_settings,
            #[cfg(desktop)]
            notifying::desktop_notify,
            #[cfg(desktop)]
            notifying::desktop_close_notice,
            #[cfg(desktop)]
            notifying::desktop_waiting,
            background::desktop_window,
            #[cfg(target_os = "linux")]
            opened::opened_files,
            #[cfg(target_os = "linux")]
            opened::read_opened_file,
            #[cfg(desktop)]
            app_lock::desktop_lock_state,
            language::desktop_language,
            crash::crash_report,
            linkmedia::link_media_sites,
            linkmedia::telegram_link_media,
            songs::song_link_details,
            songs::song_link_audio,
            export::export_chat,
            export::export_progress,
            export::stop_export,
            songs::song_folder,
            songs::song_folder_file,
            speech::speech_state,
            speech::speech_news,
            speech::speech_choose,
            speech::speech_download,
            speech::speech_stop_download,
            speech::speech_delete,
            speech::speech_transcribe,
            speech::speech_cancel,
            speech::speech_kept,
            speech::speech_keep,
            speech::speech_forget,
            telegram_open_secret,
            telegram_presence,
            telegram_saved_messages,
            telegram_mark_read,
            telegram_resend,
            telegram_delete_messages,
            telegram_logout,
            telegram_restore,
            telegram_file_path,
            telegram_save_file,
            save_text,
            media_server,
            file_head,
            open_file,
            media_stream,
            telegram_send_album,
            telegram_edit_message,
            telegram_forward_messages,
            telegram_react,
            telegram_message_actions,
            telegram_translate,
            telegram_chat_action,
            telegram_open_link,
            telegram_membership,
            telegram_join_chat,
            telegram_join_by_invite,
            telegram_set_online,
            telegram_network_changed,
            telegram_custom_emoji,
            telegram_shared_media,
            telegram_open_content,
            telegram_shared_counts,
            telegram_saved_topics,
            telegram_chat_profile,
            telegram_saved_topic_messages,
            open_link,
            telegram_pinned_message,
            telegram_set_message_pinned,
            telegram_set_pinned,
            telegram_set_archived,
            telegram_set_muted,
            telegram_delete_chat,
            telegram_set_auto_delete,
            telegram_set_chat_read,
            telegram_search_chats,
            telegram_search_messages,
            telegram_search_chat_messages,
            telegram_chat_members,
            telegram_message_details,
            telegram_deleted_messages,
            telegram_clear_deleted,
            telegram_messages_around,
            telegram_messages_after,
            telegram_forum_topics,
            telegram_forum_topic,
            telegram_comment_thread,
            telegram_first_message,
            telegram_cancel_first_message,
            telegram_background_download,
            telegram_forward_target,
            telegram_sticker_packs,
            telegram_sticker_pack,
            telegram_recent_stickers,
            telegram_search_stickers,
            share::across,
            telegram_set_sticker_pack_installed,
            telegram_send_sticker
        ])))
        .build(context())
        .expect("error while building tauri application")
        .run(|_app, event| {
            // The main window closing may only hide it (background.rs).
            #[cfg(desktop)]
            if let tauri::RunEvent::WindowEvent {
                label,
                event: tauri::WindowEvent::CloseRequested { api, .. },
                ..
            } = &event
            {
                if label == "main" && (background::closing(_app) || background::leaving(_app)) {
                    api.prevent_close();
                }
            }
            #[cfg(desktop)]
            if let tauri::RunEvent::WindowEvent {
                label,
                event: tauri::WindowEvent::Focused(_) | tauri::WindowEvent::Resized(_),
                ..
            } = &event
            {
                if label == "main" {
                    background::changed(_app);
                }
            }
            // The networks' clients write what they still hold before the app
            // ends, so their sessions stay whole.
            if let tauri::RunEvent::Exit = event {
                tauri::async_runtime::block_on(dispatch::handed_over());
                tauri::async_runtime::block_on(whatsapp::close());
                tauri::async_runtime::block_on(messenger::close());
                tauri::async_runtime::block_on(instagram::close());
                tauri::async_runtime::block_on(discord::close());
                tauri::async_runtime::block_on(tiktok::close());
                if let Some(registry) = dispatch::registered() {
                    for network in registry.all() {
                        tauri::async_runtime::block_on(network.close());
                    }
                }
                // TDLib does not live through exit(), which destroys what it
                // uses: it aborted the app there (docs/plans/crash-reports.md).
                let ended = crm_chat_telegram::quit::end();
                // Android means its apps to be killed, not to exit: other
                // threads, Java's too, run on. So neither there, nor with
                // TDLib still open, is anything destroyed.
                #[cfg(any(target_os = "linux", target_os = "android"))]
                if cfg!(target_os = "android") || !ended {
                    unsafe { libc::_exit(0) };
                }
            }
        });
}

#[cfg(test)]
mod tests {

    #[test]
    fn the_window_stays_on_the_app_page() {
        let allowed = |url: &str| super::stays_local(&url.parse().expect("url"));
        assert!(allowed("tauri://localhost/index.html"));
        assert!(allowed("http://tauri.localhost/"));
        assert!(allowed("blob:tauri://localhost/1234"));
        assert!(allowed("about:blank"));
        assert!(!allowed("https://telegram.org/blog"));
        assert!(!allowed("https://example.com/"));
        assert!(!allowed("http://tauri.localhost.example.com/"));
        assert!(!allowed("file:///etc/passwd"));
    }
    /// The names of the Tauri commands this crate defines, in every module
    /// that has some (`networks::COMMAND_SOURCES`).
    fn defined() -> Vec<String> {
        super::networks::COMMAND_SOURCES
            .iter()
            .flat_map(|source| source.split("#[tauri::command]").skip(1))
            .filter_map(|after| {
                let after = after.trim_start();
                let after = after.strip_prefix("pub(crate) ").unwrap_or(after);
                let after = after.strip_prefix("async fn ")?;
                Some(after.split('(').next()?.trim().to_owned())
            })
            .collect()
    }

    /// Every command the page can call is allowed: in the app manifest
    /// (build.rs) and in the window's capability. A command missing from
    /// either fails in the desktop and Android apps alone, since the browser
    /// does not go through Tauri.
    #[test]
    fn every_command_is_allowed() {
        let build = include_str!("../build.rs");
        let capability = include_str!("../capabilities/default.json");
        let commands = defined();
        assert!(commands.len() > 20, "found {} commands", commands.len());
        for command in commands {
            assert!(
                build.contains(&format!("\"{command}\"")),
                "{command} is not in build.rs's app manifest"
            );
            let permission = format!("\"allow-{}\"", command.replace('_', "-"));
            assert!(
                capability.contains(&permission),
                "{command} is not allowed in capabilities/default.json"
            );
        }
    }
}
