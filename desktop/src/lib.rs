use std::future::Future;
use std::pin::Pin;
use tauri::Manager;

/// A command's work as a heap future.
///
/// In release builds Tauri builds an async command's future on the thread
/// that received the call and moves it by value into the task it spawns. On
/// Android that thread is the WebView's JavaBridge thread, whose stack is
/// small: `telegram_restore`'s future (about 165 KB with Tauri's wrapper)
/// overflowed it at startup. Boxed, a command's own future holds only its
/// arguments and a pointer; the work is built when the task first runs, on
/// the async runtime.
fn on_heap<F: Future>(work: F) -> Pin<Box<F>> {
    Box::pin(work)
}

struct TelegramState {
    client: std::sync::Mutex<Option<std::sync::Arc<crm_chat_telegram::Client>>>,
}

fn client(app: &tauri::AppHandle) -> Result<std::sync::Arc<crm_chat_telegram::Client>, String> {
    let state = app
        .try_state::<TelegramState>()
        .ok_or("Telegram is not running")?;
    let mut guard = state.client.lock().expect("telegram state");
    if let Some(client) = guard.as_ref() {
        return Ok(std::sync::Arc::clone(client));
    }
    let root = app
        .path()
        .app_data_dir()
        .map_err(|_| "could not resolve the desktop data directory".to_owned())?
        .join("tdlib");
    let client = std::sync::Arc::new(crm_chat_telegram::Client::open(root)?);
    *guard = Some(std::sync::Arc::clone(&client));
    Ok(client)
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
        if qr {
            client.begin_qr(&id, api_id, &api_hash).await
        } else {
            client.begin_phone(&id, api_id, &api_hash, &phone).await
        }
    })
    .await
}

#[tauri::command]
async fn telegram_submit_code(
    app: tauri::AppHandle,
    id: String,
    code: String,
) -> Result<crm_chat_telegram::AuthStep, String> {
    on_heap(async move { client(&app)?.submit_code(&id, &code).await }).await
}

#[tauri::command]
async fn telegram_submit_password(
    app: tauri::AppHandle,
    id: String,
    password: String,
) -> Result<crm_chat_telegram::AuthStep, String> {
    on_heap(async move { client(&app)?.submit_password(&id, &password).await }).await
}

#[tauri::command]
async fn telegram_poll(
    app: tauri::AppHandle,
    id: String,
) -> Result<crm_chat_telegram::AuthStep, String> {
    on_heap(async move { client(&app)?.poll(&id).await }).await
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
) -> Result<crm_chat_telegram::Message, String> {
    on_heap(async move { client(&app)?.send_message(&id, &chat_id, &text).await }).await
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
) -> Result<Vec<crm_chat_telegram::LiveEvent>, String> {
    on_heap(async move { client(&app)?.updates(&id).await }).await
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
) -> Result<(), String> {
    on_heap(async move {
        client(&app)?
            .delete_messages(&id, &chat_id, &message_ids)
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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(TelegramState {
            client: std::sync::Mutex::new(None),
        })
        .invoke_handler(tauri::generate_handler![
            telegram_begin_login,
            telegram_submit_code,
            telegram_submit_password,
            telegram_poll,
            telegram_load_account,
            telegram_chat_previews,
            telegram_messages,
            telegram_send_message,
            telegram_set_draft,
            telegram_updates,
            telegram_file,
            telegram_send_media,
            telegram_keep,
            telegram_open_secret,
            telegram_presence,
            telegram_saved_messages,
            telegram_mark_read,
            telegram_resend,
            telegram_delete_messages,
            telegram_logout,
            telegram_restore
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
