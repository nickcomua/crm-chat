//! Messenger accounts' commands: `messenger_<command>`, with the arguments and
//! JSON of Telegram's command of the same name (the contract is in
//! `networks.rs`). The work is `crm_chat_messenger::page::Accounts`; each
//! account lives in `<app data>/messenger/<account id>/`.

use std::sync::{Arc, OnceLock};

use crm_chat_messenger::page::Accounts;
use crm_chat_messenger::ReceiptPolicy;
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
        .join("messenger");
    Ok(accounts_at(root))
}

/// The accounts under `root` (the app data directory's `messenger`), made
/// if they are not yet: Android's push handling opens them without a
/// window (`push.rs`).
pub(crate) fn accounts_at(root: std::path::PathBuf) -> Arc<Accounts> {
    Arc::clone(ACCOUNTS.get_or_init(|| {
        let accounts = Accounts::new(root, ReceiptPolicy::All);
        #[cfg(target_os = "android")]
        accounts.set_hidden(HIDDEN.load(std::sync::atomic::Ordering::SeqCst));
        Arc::new(accounts)
    }))
}

/// Android's app is in the background, for accounts not made yet.
#[cfg(target_os = "android")]
static HIDDEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Android's app went to the background or came back (`push.rs`): no account
/// is in use there. Answers at once; Messenger is told behind it.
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

/// Opens Facebook's login page in a window (`messenger_login.rs`).
fn begin(
    app: &tauri::AppHandle,
    id: &str,
    again: Option<&str>,
) -> Result<crm_chat_core::AuthStep, String> {
    crate::messenger_login::begin(app, &*accounts(app)?, id, again)
}

async fn poll(app: &tauri::AppHandle, id: &str) -> Result<crm_chat_core::AuthStep, String> {
    crate::messenger_login::poll(app, &*accounts(app)?, id).await
}

#[tauri::command]
pub(crate) async fn messenger_restore(
    app: tauri::AppHandle,
) -> Result<Vec<crm_chat_core::Account>, String> {
    on_heap(async move { accounts(&app)?.restore().await }).await
}

#[tauri::command]
pub(crate) async fn messenger_begin_login(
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
            cookie: "c_user",
            user,
        };
        let page = &crate::messenger_login::LOGIN;
        let wanted = crm_chat_messenger::network::pasted();
        paste_login::begin(&app, &*accounts, page, &id, keys, Some((wanted, again))).await
    })
    .await
}

#[tauri::command]
pub(crate) async fn messenger_poll(
    app: tauri::AppHandle,
    id: String,
) -> Result<crm_chat_core::AuthStep, String> {
    on_heap(async move { poll(&app, &id).await }).await
}

#[tauri::command]
pub(crate) async fn messenger_logout(app: tauri::AppHandle, id: String) -> Result<(), String> {
    on_heap(async move {
        crate::messenger_login::end(&app, &id);
        accounts(&app)?.logout(&id).await
    })
    .await
}

#[tauri::command]
pub(crate) async fn messenger_load_account(
    app: tauri::AppHandle,
    id: String,
) -> Result<crm_chat_core::Account, String> {
    on_heap(async move { accounts(&app)?.load_account(&id).await }).await
}

#[tauri::command]
pub(crate) async fn messenger_chat_previews(
    app: tauri::AppHandle,
    id: String,
) -> Result<Vec<crm_chat_core::ChatPreview>, String> {
    on_heap(async move { accounts(&app)?.chat_previews(&id).await }).await
}

#[tauri::command]
pub(crate) async fn messenger_messages(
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
pub(crate) async fn messenger_updates(
    app: tauri::AppHandle,
    id: String,
    first: Option<bool>,
) -> Result<Vec<crm_chat_core::LiveEvent>, String> {
    on_heap(async move { accounts(&app)?.updates(&id, first == Some(true)).await }).await
}

/// Sends a text, as a reply when `reply_to` names a message. Messenger has
/// no silent or scheduled sending: `options` is taken and left unused.
#[tauri::command]
pub(crate) async fn messenger_send_message(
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
pub(crate) async fn messenger_mark_read(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    message_ids: Vec<String>,
) -> Result<(), String> {
    on_heap(async move { accounts(&app)?.mark_read(&id, &chat_id, &message_ids).await }).await
}

#[tauri::command]
pub(crate) async fn messenger_set_draft(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    text: String,
) -> Result<(), String> {
    on_heap(async move { accounts(&app)?.set_draft(&id, &chat_id, &text).await }).await
}

#[tauri::command]
pub(crate) async fn messenger_file(
    app: tauri::AppHandle,
    id: String,
    file_id: i32,
) -> Result<String, String> {
    on_heap(async move { accounts(&app)?.file(&id, file_id).await }).await
}

#[tauri::command]
pub(crate) async fn messenger_file_path(
    app: tauri::AppHandle,
    id: String,
    file_id: i32,
) -> Result<String, String> {
    on_heap(async move { accounts(&app)?.file_path(&id, file_id).await }).await
}

#[tauri::command]
pub(crate) async fn messenger_upload_part(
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
pub(crate) async fn messenger_upload_abort(
    app: tauri::AppHandle,
    id: String,
    part: String,
) -> Result<(), String> {
    on_heap(async move { accounts(&app)?.upload_abort(&id, &part).await }).await
}

#[tauri::command]
pub(crate) async fn messenger_send_media(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    upload: crm_chat_core::Upload,
) -> Result<crm_chat_core::Message, String> {
    on_heap(async move { accounts(&app)?.send_media(&id, &chat_id, upload).await }).await
}

#[tauri::command]
pub(crate) async fn messenger_react(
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

/// Whether a chat's earlier messages can come from the encrypted backup.
#[tauri::command]
pub(crate) async fn messenger_backup(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
) -> Result<crm_chat_core::BackupState, String> {
    on_heap(async move { accounts(&app)?.backup(&id, &chat_id).await }).await
}

#[tauri::command]
pub(crate) async fn messenger_backup_check(
    app: tauri::AppHandle,
    id: String,
) -> Result<crm_chat_core::BackupCheck, String> {
    on_heap(async move { accounts(&app)?.backup_check(&id).await }).await
}

/// `secret` is the PIN or the recovery code: it is never logged, and wiped
/// after use.
#[tauri::command]
pub(crate) async fn messenger_backup_restore(
    app: tauri::AppHandle,
    id: String,
    method: crm_chat_core::BackupMethod,
    secret: Option<String>,
) -> Result<(), String> {
    on_heap(async move { accounts(&app)?.backup_restore(&id, method, secret).await }).await
}

pub(crate) fn commands() -> Handler {
    Box::new(tauri::generate_handler![
        messenger_restore,
        messenger_begin_login,
        messenger_poll,
        messenger_logout,
        messenger_load_account,
        messenger_chat_previews,
        messenger_messages,
        messenger_updates,
        messenger_send_message,
        messenger_mark_read,
        messenger_set_draft,
        messenger_file,
        messenger_file_path,
        messenger_upload_part,
        messenger_upload_abort,
        messenger_send_media,
        messenger_react,
        messenger_backup,
        messenger_backup_check,
        messenger_backup_restore,
    ])
}
