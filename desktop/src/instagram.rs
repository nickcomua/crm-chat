//! Instagram accounts' commands: `instagram_<command>`, with the arguments and
//! JSON of Telegram's command of the same name (the contract is in
//! `networks.rs`). The work is `crm_chat_instagram::page::Accounts`; each
//! account lives in `<app data>/instagram/<account id>/`.

use std::sync::{Arc, OnceLock};

use crm_chat_instagram::page::Accounts;
use crm_chat_network::LoginMethod;
use tauri::Manager;

use crate::networks::Handler;
use crate::on_heap;
use crate::paste_login::{self, Again};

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
        .join("instagram");
    Ok(accounts_at(root))
}

/// The accounts under `root` (the app data directory's `instagram`), made
/// if they are not yet: Android's push handling opens them without a
/// window (`push.rs`).
pub(crate) fn accounts_at(root: std::path::PathBuf) -> Arc<Accounts> {
    Arc::clone(ACCOUNTS.get_or_init(|| Arc::new(Accounts::new(root))))
}

/// Opens Instagram's login page in a window (`instagram_login.rs`).
fn begin(
    app: &tauri::AppHandle,
    id: &str,
    again: Option<&str>,
) -> Result<crm_chat_core::AuthStep, String> {
    crate::instagram_login::begin(app, &*accounts(app)?, id, again)
}

async fn poll(app: &tauri::AppHandle, id: &str) -> Result<crm_chat_core::AuthStep, String> {
    crate::instagram_login::poll(app, &*accounts(app)?, id).await
}

#[tauri::command]
pub(crate) async fn instagram_restore(
    app: tauri::AppHandle,
) -> Result<Vec<crm_chat_core::Account>, String> {
    on_heap(async move { accounts(&app)?.restore().await }).await
}

#[tauri::command]
pub(crate) async fn instagram_begin_login(
    app: tauri::AppHandle,
    id: String,
    method: Option<LoginMethod>,
    again: Option<String>,
) -> Result<crm_chat_core::AuthStep, String> {
    on_heap(async move {
        let Some(LoginMethod::Keys { keys }) = method else {
            return begin(&app, &id, again.as_deref());
        };
        let accounts = accounts(&app)?;
        let user = match again.as_deref() {
            Some(again) => accounts.device(again)?.map(|(user, _)| user),
            None => None,
        };
        let again = Again {
            cookie: "ds_user_id",
            user,
        };
        let page = &crate::instagram_login::LOGIN;
        let wanted = crm_chat_instagram::network::pasted();
        paste_login::begin(&app, &*accounts, page, &id, keys, Some((wanted, again))).await
    })
    .await
}

#[tauri::command]
pub(crate) async fn instagram_poll(
    app: tauri::AppHandle,
    id: String,
) -> Result<crm_chat_core::AuthStep, String> {
    on_heap(async move { poll(&app, &id).await }).await
}

#[tauri::command]
pub(crate) async fn instagram_logout(app: tauri::AppHandle, id: String) -> Result<(), String> {
    on_heap(async move {
        crate::instagram_login::end(&app, &id);
        accounts(&app)?.logout(&id).await
    })
    .await
}

#[tauri::command]
pub(crate) async fn instagram_load_account(
    app: tauri::AppHandle,
    id: String,
) -> Result<crm_chat_core::Account, String> {
    on_heap(async move { accounts(&app)?.load_account(&id).await }).await
}

#[tauri::command]
pub(crate) async fn instagram_chat_previews(
    app: tauri::AppHandle,
    id: String,
) -> Result<Vec<crm_chat_core::ChatPreview>, String> {
    on_heap(async move { accounts(&app)?.chat_previews(&id).await }).await
}

#[tauri::command]
pub(crate) async fn instagram_messages(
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
pub(crate) async fn instagram_updates(
    app: tauri::AppHandle,
    id: String,
    first: Option<bool>,
) -> Result<Vec<crm_chat_core::LiveEvent>, String> {
    on_heap(async move { accounts(&app)?.updates(&id, first == Some(true)).await }).await
}

/// Sends a text, as a reply when `reply_to` names a message. Instagram has
/// no silent or scheduled sending: `options` is taken and left unused.
#[tauri::command]
pub(crate) async fn instagram_send_message(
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
pub(crate) async fn instagram_mark_read(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    message_ids: Vec<String>,
) -> Result<(), String> {
    on_heap(async move { accounts(&app)?.mark_read(&id, &chat_id, &message_ids).await }).await
}

#[tauri::command]
pub(crate) async fn instagram_network_changed(
    app: tauri::AppHandle,
    id: String,
) -> Result<(), String> {
    on_heap(async move { accounts(&app)?.network_changed(&id).await }).await
}

#[tauri::command]
pub(crate) async fn instagram_try_again(app: tauri::AppHandle, id: String) -> Result<(), String> {
    on_heap(async move { accounts(&app)?.try_again(&id).await }).await
}

#[tauri::command]
pub(crate) async fn instagram_more_chats(
    app: tauri::AppHandle,
    id: String,
    all: bool,
) -> Result<(), String> {
    on_heap(async move { accounts(&app)?.more_chats(&id, all).await }).await
}

#[tauri::command]
pub(crate) async fn instagram_set_draft(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    text: String,
) -> Result<(), String> {
    on_heap(async move { accounts(&app)?.set_draft(&id, &chat_id, &text).await }).await
}

#[tauri::command]
pub(crate) async fn instagram_file(
    app: tauri::AppHandle,
    id: String,
    file_id: i32,
) -> Result<String, String> {
    on_heap(async move { accounts(&app)?.file(&id, file_id).await }).await
}

#[tauri::command]
pub(crate) async fn instagram_file_path(
    app: tauri::AppHandle,
    id: String,
    file_id: i32,
) -> Result<String, String> {
    on_heap(async move { accounts(&app)?.file_path(&id, file_id).await }).await
}

#[tauri::command]
pub(crate) async fn instagram_upload_part(
    app: tauri::AppHandle,
    id: String,
    part: Option<String>,
    offset: u64,
    data: String,
) -> Result<String, String> {
    on_heap(async move {
        accounts(&app)?
            .upload_part(&id, part.as_deref(), offset, &data)
            .await
    })
    .await
}

#[tauri::command]
pub(crate) async fn instagram_upload_abort(
    app: tauri::AppHandle,
    id: String,
    part: String,
) -> Result<(), String> {
    on_heap(async move { accounts(&app)?.upload_abort(&id, &part).await }).await
}

#[tauri::command]
pub(crate) async fn instagram_send_media(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    upload: crm_chat_core::Upload,
) -> Result<crm_chat_core::Message, String> {
    on_heap(async move { accounts(&app)?.send_media(&id, &chat_id, upload).await }).await
}

#[tauri::command]
pub(crate) async fn instagram_react(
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

/// Downloads a message's link and keeps it with the message
/// (`telegram_link_media` in `linkmedia.rs`).
#[tauri::command]
pub(crate) async fn instagram_link_media(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    message_id: String,
    url: String,
    progress_id: i32,
) -> Result<crm_chat_core::Message, String> {
    on_heap(async move {
        let accounts = accounts(&app)?;
        crate::linkmedia::instagram(
            &app,
            &accounts,
            &id,
            &chat_id,
            &message_id,
            url,
            progress_id,
        )
        .await
    })
    .await
}

pub(crate) fn commands() -> Handler {
    Box::new(tauri::generate_handler![
        instagram_restore,
        instagram_begin_login,
        instagram_poll,
        instagram_logout,
        instagram_load_account,
        instagram_chat_previews,
        instagram_messages,
        instagram_updates,
        instagram_send_message,
        instagram_mark_read,
        instagram_network_changed,
        instagram_try_again,
        instagram_more_chats,
        instagram_set_draft,
        instagram_file,
        instagram_file_path,
        instagram_upload_part,
        instagram_upload_abort,
        instagram_send_media,
        instagram_react,
        instagram_link_media,
    ])
}
