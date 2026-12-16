//! TikTok accounts' commands: `tiktok_<command>`, with the arguments and
//! JSON of Telegram's command of the same name (the contract is in
//! `networks.rs`). The work is `crm_chat_tiktok::page::Accounts`; each
//! account lives in `<app data>/tiktok/<account id>/`.

use std::sync::{Arc, OnceLock};

use crm_chat_tiktok::page::Accounts;
use tauri::Manager;

use crate::networks::Handler;
use crate::on_heap;

static ACCOUNTS: OnceLock<Arc<Accounts>> = OnceLock::new();

/// Disconnects the open accounts as the app ends (see `run` in `lib.rs`).
pub(crate) async fn close() {
    if let Some(accounts) = ACCOUNTS.get() {
        accounts.close().await;
    }
}

/// The accounts, made on the first command.
fn accounts(app: &tauri::AppHandle) -> Result<Arc<Accounts>, String> {
    if let Some(accounts) = ACCOUNTS.get() {
        return Ok(Arc::clone(accounts));
    }
    let root = app
        .path()
        .app_data_dir()
        .map_err(|_| "could not resolve the desktop data directory".to_owned())?
        .join("tiktok");
    Ok(Arc::clone(
        ACCOUNTS.get_or_init(|| Arc::new(Accounts::new(root))),
    ))
}

/// Opens TikTok's login page in a window (`tiktok_login.rs`).
#[cfg(desktop)]
fn begin(app: &tauri::AppHandle, id: &str) -> Result<crm_chat_core::AuthStep, String> {
    crate::tiktok_login::begin(app, id)
}

#[cfg(desktop)]
async fn poll(app: &tauri::AppHandle, id: &str) -> Result<crm_chat_core::AuthStep, String> {
    crate::tiktok_login::poll(app, &*accounts(app)?, id).await
}

/// A second window's cookies cannot be read on Android (Tauri answers none),
/// so the login is the desktop app's for now.
#[cfg(mobile)]
fn begin(_app: &tauri::AppHandle, _id: &str) -> Result<crm_chat_core::AuthStep, String> {
    Err("Logging in to TikTok is only in the desktop app for now.".to_owned())
}

#[cfg(mobile)]
async fn poll(app: &tauri::AppHandle, id: &str) -> Result<crm_chat_core::AuthStep, String> {
    let step = accounts(app)?.poll(id).await?;
    step.map_or_else(|| begin(app, id), Ok)
}

#[tauri::command]
pub(crate) async fn tiktok_restore(
    app: tauri::AppHandle,
) -> Result<Vec<crm_chat_core::Account>, String> {
    on_heap(async move { accounts(&app)?.restore().await }).await
}

#[tauri::command]
pub(crate) async fn tiktok_begin_login(
    app: tauri::AppHandle,
    id: String,
) -> Result<crm_chat_core::AuthStep, String> {
    on_heap(async move { begin(&app, &id) }).await
}

#[tauri::command]
pub(crate) async fn tiktok_poll(
    app: tauri::AppHandle,
    id: String,
) -> Result<crm_chat_core::AuthStep, String> {
    on_heap(async move { poll(&app, &id).await }).await
}

#[tauri::command]
pub(crate) async fn tiktok_logout(app: tauri::AppHandle, id: String) -> Result<(), String> {
    on_heap(async move {
        #[cfg(desktop)]
        crate::tiktok_login::end(&app, &id);
        accounts(&app)?.logout(&id).await
    })
    .await
}

#[tauri::command]
pub(crate) async fn tiktok_load_account(
    app: tauri::AppHandle,
    id: String,
) -> Result<crm_chat_core::Account, String> {
    on_heap(async move { accounts(&app)?.load_account(&id).await }).await
}

#[tauri::command]
pub(crate) async fn tiktok_chat_previews(
    app: tauri::AppHandle,
    id: String,
) -> Result<Vec<crm_chat_core::ChatPreview>, String> {
    on_heap(async move { accounts(&app)?.chat_previews(&id).await }).await
}

#[tauri::command]
pub(crate) async fn tiktok_messages(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    before: Option<String>,
) -> Result<Vec<crm_chat_core::Message>, String> {
    on_heap(async move {
        accounts(&app)?
            .messages(&id, &chat_id, before.as_deref())
            .await
    })
    .await
}

#[tauri::command]
pub(crate) async fn tiktok_updates(
    app: tauri::AppHandle,
    id: String,
    first: Option<bool>,
) -> Result<Vec<crm_chat_core::LiveEvent>, String> {
    on_heap(async move { accounts(&app)?.updates(&id, first == Some(true)).await }).await
}

/// Puts a text in line to be sent, as a reply when `reply_to` names a message;
/// its outcome comes with `tiktok_updates`. TikTok has no silent or scheduled
/// sending: `options` is taken and left unused.
#[tauri::command]
pub(crate) async fn tiktok_send_message(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    text: String,
    reply_to: Option<String>,
    options: Option<crm_chat_core::SendOptions>,
) -> Result<crm_chat_core::Message, String> {
    let _ = options;
    on_heap(async move {
        accounts(&app)?
            .send_message(&id, &chat_id, &text, reply_to.as_deref())
            .await
    })
    .await
}

#[tauri::command]
pub(crate) async fn tiktok_mark_read(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    message_ids: Vec<String>,
) -> Result<(), String> {
    on_heap(async move { accounts(&app)?.mark_read(&id, &chat_id, &message_ids).await }).await
}

#[tauri::command]
pub(crate) async fn tiktok_set_draft(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    text: String,
) -> Result<(), String> {
    on_heap(async move { accounts(&app)?.set_draft(&id, &chat_id, &text).await }).await
}

#[tauri::command]
pub(crate) async fn tiktok_file(
    app: tauri::AppHandle,
    id: String,
    file_id: i32,
) -> Result<String, String> {
    on_heap(async move { accounts(&app)?.file(&id, file_id).await }).await
}

#[tauri::command]
pub(crate) async fn tiktok_file_path(
    app: tauri::AppHandle,
    id: String,
    file_id: i32,
) -> Result<String, String> {
    on_heap(async move { accounts(&app)?.file_path(&id, file_id).await }).await
}

/// Copies a photo to the Downloads folder (`telegram_save_file`).
#[tauri::command]
pub(crate) async fn tiktok_save_file(
    app: tauri::AppHandle,
    id: String,
    file_id: i32,
    name: String,
) -> Result<String, String> {
    on_heap(async move {
        let source = accounts(&app)?.file_path(&id, file_id).await?;
        crate::save_to_downloads(&app, source, name).await
    })
    .await
}

/// Photos and files cannot be sent to TikTok yet: this and
/// `tiktok_send_media` answer with that, before the page streams a file here.
#[tauri::command]
pub(crate) async fn tiktok_upload_part(
    app: tauri::AppHandle,
    id: String,
) -> Result<String, String> {
    on_heap(async move {
        accounts(&app)?
            .send_media(&id)
            .await
            .map(|message| message.id)
    })
    .await
}

#[tauri::command]
pub(crate) async fn tiktok_send_media(
    app: tauri::AppHandle,
    id: String,
) -> Result<crm_chat_core::Message, String> {
    on_heap(async move { accounts(&app)?.send_media(&id).await }).await
}

#[tauri::command]
pub(crate) async fn tiktok_send_album(
    app: tauri::AppHandle,
    id: String,
) -> Result<Vec<crm_chat_core::Message>, String> {
    on_heap(async move {
        accounts(&app)?
            .send_media(&id)
            .await
            .map(|message| vec![message])
    })
    .await
}

/// Sends failed messages again, when the person presses Retry.
#[tauri::command]
pub(crate) async fn tiktok_resend(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    message_ids: Vec<String>,
) -> Result<(), String> {
    on_heap(async move { accounts(&app)?.resend(&id, &chat_id, &message_ids).await }).await
}

#[tauri::command]
pub(crate) async fn tiktok_delete_messages(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    message_ids: Vec<String>,
    revoke: bool,
) -> Result<(), String> {
    on_heap(async move {
        accounts(&app)?
            .delete_messages(&id, &chat_id, &message_ids, revoke)
            .await
    })
    .await
}

#[tauri::command]
pub(crate) async fn tiktok_message_actions(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    message_id: String,
) -> Result<crm_chat_core::MessageActions, String> {
    on_heap(async move {
        accounts(&app)?
            .message_actions(&id, &chat_id, &message_id)
            .await
    })
    .await
}

#[tauri::command]
pub(crate) async fn tiktok_react(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    message_id: String,
    emoji: String,
    add: bool,
) -> Result<(), String> {
    on_heap(async move {
        accounts(&app)?
            .react(&id, &chat_id, &message_id, &emoji, add)
            .await
    })
    .await
}

pub(crate) fn commands() -> Handler {
    Box::new(tauri::generate_handler![
        tiktok_restore,
        tiktok_begin_login,
        tiktok_poll,
        tiktok_logout,
        tiktok_load_account,
        tiktok_chat_previews,
        tiktok_messages,
        tiktok_updates,
        tiktok_send_message,
        tiktok_mark_read,
        tiktok_set_draft,
        tiktok_file,
        tiktok_file_path,
        tiktok_save_file,
        tiktok_upload_part,
        tiktok_send_media,
        tiktok_send_album,
        tiktok_resend,
        tiktok_delete_messages,
        tiktok_message_actions,
        tiktok_react,
    ])
}
