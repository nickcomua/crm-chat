//! WhatsApp accounts' commands: `whatsapp_<command>`, with the arguments and
//! JSON of Telegram's command of the same name (the contract is in
//! `networks.rs`). The work is `crm_chat_whatsapp::page::Accounts`; each
//! account lives in `<app data>/whatsapp/<account id>/`.

use std::sync::{Arc, OnceLock};

use crm_chat_whatsapp::page::Accounts;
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
        .join("whatsapp");
    Ok(accounts_at(root))
}

/// The accounts under `root` (the app data directory's `whatsapp`), made if
/// they are not yet: Android's push handling opens them without a window
/// (`push.rs`).
pub(crate) fn accounts_at(root: std::path::PathBuf) -> Arc<Accounts> {
    Arc::clone(ACCOUNTS.get_or_init(|| {
        let accounts = Accounts::new(root);
        #[cfg(target_os = "android")]
        accounts.set_hidden(HIDDEN.load(std::sync::atomic::Ordering::SeqCst));
        Arc::new(accounts)
    }))
}

/// Android's app is in the background, for accounts not made yet.
#[cfg(target_os = "android")]
static HIDDEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Android's app went to the background or came back (`push.rs`): no account
/// shows online there. Answers at once; WhatsApp is told behind it.
#[cfg(target_os = "android")]
pub(crate) fn set_hidden(hidden: bool) {
    HIDDEN.store(hidden, std::sync::atomic::Ordering::SeqCst);
    let Some(accounts) = ACCOUNTS.get() else {
        return;
    };
    accounts.set_hidden(hidden);
    let accounts = Arc::clone(accounts);
    tauri::async_runtime::spawn(async move { accounts.tell_hidden().await });
}

#[tauri::command]
pub(crate) async fn whatsapp_restore(
    app: tauri::AppHandle,
) -> Result<Vec<crm_chat_core::Account>, String> {
    on_heap(async move { accounts(&app)?.restore().await }).await
}

#[tauri::command]
pub(crate) async fn whatsapp_begin_login(
    app: tauri::AppHandle,
    id: String,
) -> Result<crm_chat_core::AuthStep, String> {
    on_heap(async move { accounts(&app)?.begin_login(&id).await }).await
}

#[tauri::command]
pub(crate) async fn whatsapp_poll(
    app: tauri::AppHandle,
    id: String,
) -> Result<crm_chat_core::AuthStep, String> {
    on_heap(async move { accounts(&app)?.poll(&id).await }).await
}

#[tauri::command]
pub(crate) async fn whatsapp_logout(app: tauri::AppHandle, id: String) -> Result<(), String> {
    on_heap(async move { accounts(&app)?.logout(&id).await }).await
}

#[tauri::command]
pub(crate) async fn whatsapp_load_account(
    app: tauri::AppHandle,
    id: String,
) -> Result<crm_chat_core::Account, String> {
    on_heap(async move { accounts(&app)?.load_account(&id).await }).await
}

#[tauri::command]
pub(crate) async fn whatsapp_saved_messages(
    app: tauri::AppHandle,
    id: String,
) -> Result<crm_chat_core::Chat, String> {
    on_heap(async move { accounts(&app)?.saved_messages(&id).await }).await
}

#[tauri::command]
pub(crate) async fn whatsapp_chat_previews(
    app: tauri::AppHandle,
    id: String,
) -> Result<Vec<crm_chat_core::ChatPreview>, String> {
    on_heap(async move { accounts(&app)?.chat_previews(&id).await }).await
}

#[tauri::command]
pub(crate) async fn whatsapp_messages(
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
pub(crate) async fn whatsapp_updates(
    app: tauri::AppHandle,
    id: String,
    first: Option<bool>,
) -> Result<Vec<crm_chat_core::LiveEvent>, String> {
    on_heap(async move { accounts(&app)?.updates(&id, first == Some(true)).await }).await
}

/// Sends a text, as a reply when `reply_to` names a message. Of `options`,
/// WhatsApp has only the link's card: no silent or scheduled sending.
#[tauri::command]
pub(crate) async fn whatsapp_send_message(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    text: String,
    reply_to: Option<String>,
    options: Option<crm_chat_core::SendOptions>,
) -> Result<crm_chat_core::Message, String> {
    let link = options.and_then(|options| options.link);
    on_heap(async move {
        accounts(&app)?
            .send_message(&id, &chat_id, &text, reply_to.as_deref(), link.as_ref())
            .await
    })
    .await
}

#[tauri::command]
pub(crate) async fn whatsapp_mark_read(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    message_ids: Vec<String>,
) -> Result<(), String> {
    on_heap(async move { accounts(&app)?.mark_read(&id, &chat_id, &message_ids).await }).await
}

#[tauri::command]
pub(crate) async fn whatsapp_set_draft(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    text: String,
) -> Result<(), String> {
    on_heap(async move { accounts(&app)?.set_draft(&id, &chat_id, &text).await }).await
}

#[tauri::command]
pub(crate) async fn whatsapp_file(
    app: tauri::AppHandle,
    id: String,
    file_id: i32,
) -> Result<String, String> {
    on_heap(async move { accounts(&app)?.file(&id, file_id).await }).await
}

#[tauri::command]
pub(crate) async fn whatsapp_file_path(
    app: tauri::AppHandle,
    id: String,
    file_id: i32,
) -> Result<String, String> {
    on_heap(async move { accounts(&app)?.file_path(&id, file_id).await }).await
}

#[tauri::command]
pub(crate) async fn whatsapp_upload_part(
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
pub(crate) async fn whatsapp_upload_abort(
    app: tauri::AppHandle,
    id: String,
    part: String,
) -> Result<(), String> {
    on_heap(async move { accounts(&app)?.upload_abort(&id, &part).await }).await
}

#[tauri::command]
pub(crate) async fn whatsapp_send_media(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    upload: crm_chat_core::Upload,
) -> Result<crm_chat_core::Message, String> {
    on_heap(async move { accounts(&app)?.send_media(&id, &chat_id, upload).await }).await
}

#[tauri::command]
pub(crate) async fn whatsapp_react(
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
        whatsapp_restore,
        whatsapp_begin_login,
        whatsapp_poll,
        whatsapp_logout,
        whatsapp_load_account,
        whatsapp_chat_previews,
        whatsapp_saved_messages,
        whatsapp_messages,
        whatsapp_updates,
        whatsapp_send_message,
        whatsapp_mark_read,
        whatsapp_set_draft,
        whatsapp_file,
        whatsapp_file_path,
        whatsapp_upload_part,
        whatsapp_upload_abort,
        whatsapp_send_media,
        whatsapp_react,
    ])
}
