//! The web shell's Telegram client. It is `crm_chat_telegram::Client`, the
//! same code the desktop shell runs, compiled to wasm32-unknown-emscripten
//! with TDLib linked into the module.
//!
//! The API is the desktop shell's Tauri commands: `invoke(command, args)`
//! takes the same command names and camelCase arguments and resolves to the
//! same JSON, so `web/src/telegram.ts` has one code path for both shells.
//! Errors reject with the same strings.
//!
//! The module runs in a dedicated worker (`web/src/telegramWorker.ts`).
//! TDLib's databases live in the Origin Private File System, through
//! Emscripten's WasmFS OPFS backend mounted at [`DATABASE_ROOT`] by [`open`].
//! OPFS is asynchronous, so the module is built with JSPI: code that touches
//! files runs on a stack entered through the `crm_run_suspendable` export
//! (see `crates/telegram/src/rt.rs` and `pre.js`).

#[cfg(target_os = "emscripten")]
mod web {
    use std::cell::OnceCell;
    use std::ffi::{c_char, c_void, CString};
    use std::panic::AssertUnwindSafe;
    use std::path::PathBuf;
    use std::sync::Arc;

    use crm_chat_telegram::{Client, LaterChange, LaterFile};
    use serde::Serialize;
    use serde_json::Value;
    use wasm_bindgen::prelude::*;

    /// TDLib's databases, one directory per account: the OPFS mount point.
    pub const DATABASE_ROOT: &str = "/tdlib";

    /// The app's own stickers: beside the accounts, under a name that is no
    /// account's.
    const STICKERS: &str = "/tdlib/.stickers";

    /// Telegram alone, for the commands that reach over networks.
    struct Browser;

    impl crm_chat_share::Hub for Browser {
        fn network(
            &self,
            name: &str,
        ) -> crm_chat_network::Result<Arc<dyn crm_chat_network::Network>> {
            if name != "telegram" {
                return Err(crm_chat_network::Error::unsupported(name));
            }
            Ok(Arc::new(crm_chat_telegram::Telegram::new(client()?, 0, "")))
        }

        fn stickers(&self) -> crm_chat_network::Result<PathBuf> {
            Ok(STICKERS.into())
        }
    }

    thread_local! {
        static CLIENT: OnceCell<Arc<Client>> = const { OnceCell::new() };
    }

    unsafe extern "C" {
        // Emscripten's WasmFS API (emscripten/wasmfs.h).
        fn wasmfs_create_opfs_backend() -> *mut c_void;
        fn wasmfs_create_directory(path: *const c_char, mode: u32, backend: *mut c_void) -> i32;
    }

    /// The `crm_run_suspendable` export: runs a queued file-system task. JSPI
    /// wraps it (`-sJSPI_EXPORTS`), so the task may suspend on OPFS.
    #[no_mangle]
    pub extern "C" fn crm_run_suspendable(task: u32) {
        crm_chat_telegram::run_suspendable_task(task);
    }

    /// Mounts the Origin Private File System at [`DATABASE_ROOT`] and opens
    /// the client. The host calls this once, before the first [`invoke`].
    #[wasm_bindgen]
    pub fn open() -> js_sys::Promise {
        wasm_bindgen_futures::future_to_promise(AssertUnwindSafe(async move {
            if CLIENT.with(|cell| cell.get().is_some()) {
                return Ok(JsValue::UNDEFINED);
            }
            let mounted = crm_chat_telegram::blocking(|| {
                let path = CString::new(DATABASE_ROOT).expect("database root");
                // SAFETY: plain WasmFS calls; the backend lives for the module.
                unsafe {
                    let backend = wasmfs_create_opfs_backend();
                    wasmfs_create_directory(path.as_ptr(), 0o777, backend)
                }
            })
            .await;
            if mounted != 0 {
                return Err(JsValue::from_str("could not open the browser storage"));
            }
            let client =
                Client::open(DATABASE_ROOT.into()).map_err(|error| JsValue::from_str(&error))?;
            // Before any account connects: the page tells of ghost mode later.
            let kept = crm_chat_telegram::blocking(|| {
                use crm_chat_share::ghost::{Rules, FILE};
                Rules::read(&PathBuf::from(STICKERS).with_file_name(FILE))
            });
            client.ghosts().keep(kept.await.shared());
            CLIENT
                .with(|cell| cell.set(Arc::new(client)))
                .map_err(|_| JsValue::from_str("TDLib is already open"))?;
            Ok(JsValue::UNDEFINED)
        }))
    }

    fn client() -> Result<Arc<Client>, String> {
        CLIENT
            .with(|cell| cell.get().map(Arc::clone))
            .ok_or_else(|| "TDLib is not open".to_owned())
    }

    fn text(args: &Value, key: &str) -> Result<String, String> {
        args.get(key)
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| format!("missing argument {key}"))
    }

    fn file_id(args: &Value) -> Result<i32, String> {
        args.get("fileId")
            .and_then(Value::as_i64)
            .and_then(|id| i32::try_from(id).ok())
            .ok_or_else(|| "missing argument fileId".to_owned())
    }

    fn api_id(args: &Value) -> Result<i32, String> {
        text(args, "apiId")?
            .parse()
            .map_err(|_| "API_ID_INVALID".to_owned())
    }

    fn optional_text<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
        args.get(key).and_then(Value::as_str)
    }

    fn flag(args: &Value, key: &str) -> bool {
        args.get(key).and_then(Value::as_bool) == Some(true)
    }

    fn texts(args: &Value, key: &str) -> Vec<String> {
        args.get(key)
            .cloned()
            .and_then(|ids| serde_json::from_value(ids).ok())
            .unwrap_or_default()
    }

    fn decoded<T: serde::de::DeserializeOwned>(args: &Value, key: &str) -> Result<T, String> {
        args.get(key)
            .cloned()
            .and_then(|value| serde_json::from_value(value).ok())
            .ok_or_else(|| format!("missing argument {key}"))
    }

    fn json<T: Serialize>(value: T) -> Result<String, String> {
        serde_json::to_string(&value).map_err(|_| "REQUEST_FAILED".to_owned())
    }

    /// The browser's clock, in Unix seconds.
    fn now() -> i64 {
        (js_sys::Date::now() / 1000.0) as i64
    }

    /// Reminders and snoozed chats, in a file beside the accounts' databases.
    /// The page sends these one at a time (web/src/laterClient.ts).
    async fn later(command: &str, args: &Value) -> Result<String, String> {
        let file = LaterFile::new(std::path::Path::new(DATABASE_ROOT));
        let now = now();
        match command {
            "later" => json(crm_chat_telegram::blocking(move || file.read(now)).await?),
            "later_change" => {
                let change: LaterChange = decoded(args, "change")?;
                json(crm_chat_telegram::blocking(move || file.change(change, now)).await?)
            }
            // The browser has no shell to notify: the page takes the due ones.
            _ => json(
                crm_chat_telegram::blocking(move || file.take_due(now))
                    .await?
                    .0,
            ),
        }
    }

    async fn run(command: &str, args: &Value) -> Result<String, String> {
        let client = client()?;
        match command {
            "telegram_begin_login" => {
                let id = text(args, "id")?;
                let hash = text(args, "apiHash")?;
                let step = if args.get("qr").and_then(Value::as_bool) == Some(true) {
                    client.begin_qr(&id, api_id(args)?, &hash).await
                } else {
                    let phone = text(args, "phone")?;
                    client.begin_phone(&id, api_id(args)?, &hash, &phone).await
                };
                json(client.renew_login(&id, step).await?)
            }
            "telegram_submit_code" => {
                let id = text(args, "id")?;
                let step = client.submit_code(&id, &text(args, "code")?).await;
                json(client.renew_login(&id, step).await?)
            }
            "telegram_submit_email" => {
                let id = text(args, "id")?;
                let step = client.submit_email(&id, &text(args, "address")?).await;
                json(client.renew_login(&id, step).await?)
            }
            "telegram_submit_password" => {
                let id = text(args, "id")?;
                let step = client.submit_password(&id, &text(args, "password")?).await;
                json(client.renew_login(&id, step).await?)
            }
            "telegram_poll" => {
                let id = text(args, "id")?;
                let step = client.poll(&id).await;
                json(client.renew_login(&id, step).await?)
            }
            "telegram_load_account" => json(client.load_account(&text(args, "id")?).await?),
            "telegram_messages" => {
                let before = args.get("before").and_then(Value::as_str);
                json(
                    client
                        .messages(&text(args, "id")?, &text(args, "chatId")?, before)
                        .await?,
                )
            }
            "telegram_send_message" => json(
                client
                    .send_message_with(
                        &text(args, "id")?,
                        &text(args, "chatId")?,
                        &text(args, "text")?,
                        optional_text(args, "replyTo"),
                        &decoded(args, "options").unwrap_or_default(),
                    )
                    .await?,
            ),
            // Polls (crates/telegram's polls.rs).
            "telegram_vote" => json(
                client
                    .vote(
                        &text(args, "id")?,
                        &text(args, "chatId")?,
                        &text(args, "messageId")?,
                        &decoded::<Vec<i32>>(args, "optionIds")?,
                    )
                    .await?,
            ),
            "telegram_stop_poll" => json(
                client
                    .stop_poll(
                        &text(args, "id")?,
                        &text(args, "chatId")?,
                        &text(args, "messageId")?,
                    )
                    .await?,
            ),
            "telegram_send_poll" => json(
                client
                    .send_poll(
                        &text(args, "id")?,
                        &text(args, "chatId")?,
                        &decoded(args, "poll")?,
                        &decoded(args, "options").unwrap_or_default(),
                    )
                    .await?,
            ),
            // Locations and contacts (places.rs).
            "telegram_send_location" => json(
                client
                    .send_location(
                        &text(args, "id")?,
                        &text(args, "chatId")?,
                        &decoded(args, "location")?,
                        &decoded(args, "options").unwrap_or_default(),
                    )
                    .await?,
            ),
            "telegram_start_live_location" => json(
                client
                    .start_live_location(
                        &text(args, "id")?,
                        &text(args, "chatId")?,
                        &decoded(args, "point")?,
                        decoded(args, "seconds")?,
                    )
                    .await?,
            ),
            "telegram_move_live_location" => json(
                client
                    .move_live_location(
                        &text(args, "id")?,
                        &text(args, "chatId")?,
                        &text(args, "messageId")?,
                        &decoded(args, "point")?,
                    )
                    .await?,
            ),
            "telegram_stop_live_location" => json(
                client
                    .stop_live_location(
                        &text(args, "id")?,
                        &text(args, "chatId")?,
                        &text(args, "messageId")?,
                    )
                    .await?,
            ),
            "telegram_live_shares" => json(client.live_shares(&text(args, "id")?).await?),
            "telegram_send_contact" => json(
                client
                    .send_contact(
                        &text(args, "id")?,
                        &text(args, "chatId")?,
                        &decoded(args, "contact")?,
                        &decoded(args, "options").unwrap_or_default(),
                    )
                    .await?,
            ),
            "telegram_contacts" => json(client.contacts(&text(args, "id")?).await?),
            "telegram_contact_chat" => json(
                client
                    .contact_chat(&text(args, "id")?, &decoded(args, "contact")?)
                    .await?,
            ),
            // Scheduled messages (schedule.rs).
            "telegram_scheduled_messages" => json(
                client
                    .scheduled_messages(&text(args, "id")?, &text(args, "chatId")?)
                    .await?,
            ),
            "telegram_reschedule" => json(
                client
                    .reschedule(
                        &text(args, "id")?,
                        &text(args, "chatId")?,
                        &text(args, "messageId")?,
                        decoded(args, "schedule").ok(),
                    )
                    .await?,
            ),
            "telegram_set_draft" => json(
                client
                    .set_draft(
                        &text(args, "id")?,
                        &text(args, "chatId")?,
                        &text(args, "text")?,
                    )
                    .await?,
            ),
            "telegram_updates" => json(
                client
                    .updates(&text(args, "id")?, flag(args, "first"))
                    .await?,
            ),
            "telegram_file" => json(client.file(&text(args, "id")?, file_id(args)?).await?),
            "telegram_file_path" => {
                json(client.file_path(&text(args, "id")?, file_id(args)?).await?)
            }
            "telegram_send_media" => json(
                client
                    .send_media(
                        &text(args, "id")?,
                        &text(args, "chatId")?,
                        decoded(args, "upload")?,
                    )
                    .await?,
            ),
            "telegram_send_album" => json(
                client
                    .send_album(
                        &text(args, "id")?,
                        &text(args, "chatId")?,
                        decoded(args, "uploads")?,
                    )
                    .await?,
            ),
            "telegram_upload_part" => json(
                client
                    .upload_part(
                        &text(args, "id")?,
                        optional_text(args, "part"),
                        args.get("offset")
                            .and_then(Value::as_u64)
                            .ok_or("missing argument offset")?,
                        optional_text(args, "data").ok_or("missing argument data")?,
                    )
                    .await?,
            ),
            "telegram_upload_abort" => json(
                client
                    .upload_abort(&text(args, "id")?, &text(args, "part")?)
                    .await?,
            ),
            "telegram_keep" => json(
                client
                    .keep(
                        &text(args, "id")?,
                        &text(args, "chatId")?,
                        &text(args, "messageId")?,
                    )
                    .await?,
            ),
            "telegram_open_secret" => json(
                client
                    .open_secret(
                        &text(args, "id")?,
                        &text(args, "chatId")?,
                        &text(args, "messageId")?,
                    )
                    .await?,
            ),
            "telegram_saved_messages" => json(client.saved_messages(&text(args, "id")?).await?),
            "telegram_presence" => json(
                client
                    .presence(&text(args, "id")?, &text(args, "chatId")?)
                    .await?,
            ),
            "telegram_resend" | "telegram_delete_messages" => {
                let ids = texts(args, "messageIds");
                let (id, chat) = (text(args, "id")?, text(args, "chatId")?);
                json(if command == "telegram_resend" {
                    client.resend(&id, &chat, &ids).await?
                } else {
                    // A failed send given up is deleted for everyone.
                    let revoke = args.get("revoke").and_then(Value::as_bool) != Some(false);
                    client.delete_messages(&id, &chat, &ids, revoke).await?
                })
            }
            "telegram_edit_message" => json(
                client
                    .edit_message(
                        &text(args, "id")?,
                        &text(args, "chatId")?,
                        &text(args, "messageId")?,
                        &text(args, "text")?,
                    )
                    .await?,
            ),
            "telegram_open_content" => json(
                client
                    .open_content(
                        &text(args, "id")?,
                        &text(args, "chatId")?,
                        &text(args, "messageId")?,
                    )
                    .await?,
            ),
            "telegram_shared_media" => json(
                client
                    .shared_media(
                        &text(args, "id")?,
                        &text(args, "chatId")?,
                        decoded(args, "kind")?,
                        optional_text(args, "from"),
                        optional_text(args, "topic"),
                    )
                    .await?,
            ),
            "telegram_shared_counts" => json(
                client
                    .shared_counts(
                        &text(args, "id")?,
                        &text(args, "chatId")?,
                        optional_text(args, "topic"),
                    )
                    .await?,
            ),
            "telegram_saved_topics" => json(client.saved_topics(&text(args, "id")?).await?),
            "telegram_saved_topic_messages" => json(
                client
                    .saved_topic_messages(
                        &text(args, "id")?,
                        &text(args, "topic")?,
                        optional_text(args, "from"),
                    )
                    .await?,
            ),
            "telegram_chat_profile" => json(
                client
                    .chat_profile(&text(args, "id")?, &text(args, "chatId")?)
                    .await?,
            ),
            "telegram_custom_emoji" => json(
                client
                    .custom_emoji(&text(args, "id")?, &texts(args, "ids"))
                    .await?,
            ),
            "telegram_forward_messages" => json(
                client
                    .forward_messages(
                        &text(args, "id")?,
                        &text(args, "fromChatId")?,
                        &texts(args, "messageIds"),
                        &text(args, "toChatId")?,
                    )
                    .await?,
            ),
            "telegram_react" => json(
                client
                    .react(
                        &text(args, "id")?,
                        &text(args, "chatId")?,
                        &text(args, "messageId")?,
                        &text(args, "emoji")?,
                        flag(args, "add"),
                    )
                    .await?,
            ),
            "telegram_message_actions" => json(
                client
                    .message_actions(
                        &text(args, "id")?,
                        &text(args, "chatId")?,
                        &text(args, "messageId")?,
                    )
                    .await?,
            ),
            "telegram_translate" => json(
                client
                    .translate(
                        &text(args, "id")?,
                        &text(args, "chatId")?,
                        &text(args, "messageId")?,
                        &text(args, "language")?,
                    )
                    .await?,
            ),
            // Typing status and joining chats (typing.rs, join.rs).
            "telegram_chat_action" => json(
                client
                    .chat_action(
                        &text(args, "id")?,
                        &text(args, "chatId")?,
                        decoded::<crm_chat_telegram::Activity>(args, "action")?,
                    )
                    .await?,
            ),
            "telegram_open_link" => json(
                client
                    .open_link(&text(args, "id")?, &text(args, "url")?)
                    .await?,
            ),
            "telegram_membership" => json(
                client
                    .membership(&text(args, "id")?, &text(args, "chatId")?)
                    .await?,
            ),
            "telegram_join_chat" => json(
                client
                    .join_chat(&text(args, "id")?, &text(args, "chatId")?)
                    .await?,
            ),
            "telegram_join_by_invite" => json(
                client
                    .join_by_invite(&text(args, "id")?, &text(args, "link")?)
                    .await?,
            ),
            "telegram_set_online" => json(
                client
                    .set_online(&text(args, "id")?, flag(args, "online"))
                    .await?,
            ),
            "telegram_network_changed" => json(client.network_changed(&text(args, "id")?).await?),
            "telegram_pinned_message" => json(
                client
                    .pinned_message(&text(args, "id")?, &text(args, "chatId")?)
                    .await?,
            ),
            "telegram_set_message_pinned" => json(
                client
                    .set_message_pinned(
                        &text(args, "id")?,
                        &text(args, "chatId")?,
                        &text(args, "messageId")?,
                        flag(args, "pinned"),
                    )
                    .await?,
            ),
            "telegram_set_pinned" => json(
                client
                    .set_pinned(
                        &text(args, "id")?,
                        &text(args, "chatId")?,
                        flag(args, "pinned"),
                        flag(args, "archived"),
                    )
                    .await?,
            ),
            "telegram_set_archived" => json(
                client
                    .set_archived(
                        &text(args, "id")?,
                        &text(args, "chatId")?,
                        flag(args, "archived"),
                    )
                    .await?,
            ),
            "telegram_set_muted" => json(
                client
                    .set_muted(
                        &text(args, "id")?,
                        &text(args, "chatId")?,
                        flag(args, "muted"),
                    )
                    .await?,
            ),
            "telegram_delete_chat" => json(
                client
                    .delete_chat(
                        &text(args, "id")?,
                        &text(args, "chatId")?,
                        flag(args, "revoke"),
                    )
                    .await?,
            ),
            "telegram_set_auto_delete" => json(
                client
                    .set_auto_delete(
                        &text(args, "id")?,
                        &text(args, "chatId")?,
                        decoded(args, "seconds")?,
                    )
                    .await?,
            ),
            "telegram_set_chat_read" => json(
                client
                    .set_chat_read(
                        &text(args, "id")?,
                        &text(args, "chatId")?,
                        flag(args, "read"),
                    )
                    .await?,
            ),
            "telegram_search_chats" => json(
                client
                    .search_chats(&text(args, "id")?, &text(args, "query")?)
                    .await?,
            ),
            "telegram_search_messages" => json(
                client
                    .search_messages(&text(args, "id")?, &text(args, "query")?)
                    .await?,
            ),
            "telegram_search_chat_messages" => json(
                client
                    .search_chat_from(
                        &text(args, "id")?,
                        &text(args, "chatId")?,
                        &text(args, "query")?,
                        optional_text(args, "sender"),
                    )
                    .await?,
            ),
            "telegram_chat_members" => json(
                client
                    .chat_members(
                        &text(args, "id")?,
                        &text(args, "chatId")?,
                        &text(args, "query")?,
                    )
                    .await?,
            ),
            "telegram_message_details" => json(
                client
                    .message_details(
                        &text(args, "id")?,
                        &text(args, "chatId")?,
                        &text(args, "messageId")?,
                    )
                    .await?,
            ),
            "telegram_deleted_messages" => json(
                client
                    .deleted_messages(&text(args, "id")?, &text(args, "chatId")?)
                    .await?,
            ),
            "telegram_clear_deleted" => json(
                client
                    .clear_deleted(&text(args, "id")?, &text(args, "chatId")?)
                    .await?,
            ),
            "telegram_messages_around" => json(
                client
                    .messages_around(
                        &text(args, "id")?,
                        &text(args, "chatId")?,
                        &text(args, "messageId")?,
                    )
                    .await?,
            ),
            "telegram_messages_after" => json(
                client
                    .messages_after(
                        &text(args, "id")?,
                        &text(args, "chatId")?,
                        &text(args, "after")?,
                    )
                    .await?,
            ),
            "telegram_forum_topics" => json(
                client
                    .forum_topics(
                        &text(args, "id")?,
                        &text(args, "chatId")?,
                        optional_text(args, "next"),
                    )
                    .await?,
            ),
            "telegram_forum_topic" => json(
                client
                    .forum_topic(
                        &text(args, "id")?,
                        &text(args, "chatId")?,
                        args.get("topicId")
                            .and_then(Value::as_i64)
                            .and_then(|topic| i32::try_from(topic).ok())
                            .ok_or_else(|| "missing argument topicId".to_owned())?,
                    )
                    .await?,
            ),
            "telegram_comment_thread" => json(
                client
                    .comment_thread(
                        &text(args, "id")?,
                        &text(args, "chatId")?,
                        &text(args, "messageId")?,
                    )
                    .await?,
            ),
            "telegram_first_message" => json(
                client
                    .first_message(&text(args, "id")?, &text(args, "chatId")?)
                    .await?,
            ),
            "telegram_cancel_first_message" => json(
                client
                    .cancel_first_message(&text(args, "id")?, &text(args, "chatId")?)
                    .await?,
            ),
            "telegram_background_download" => json(
                client
                    .set_background_download(&text(args, "id")?, flag(args, "on"))
                    .await?,
            ),
            "telegram_forward_target" => json(
                client
                    .forward_target(
                        &text(args, "id")?,
                        &decoded::<crm_chat_telegram::Forward>(args, "forward")?,
                    )
                    .await?,
            ),
            "telegram_sticker_packs" => json(client.sticker_packs(&text(args, "id")?).await?),
            "telegram_sticker_pack" => json(
                client
                    .sticker_pack(&text(args, "id")?, &text(args, "setId")?)
                    .await?,
            ),
            "telegram_recent_stickers" => json(client.recent_stickers(&text(args, "id")?).await?),
            "telegram_search_stickers" => json(
                client
                    .search_stickers(&text(args, "id")?, &text(args, "query")?)
                    .await?,
            ),
            "across" => json(
                crm_chat_share::run(
                    &Browser,
                    &text(args, "command")?,
                    args.get("args").cloned().unwrap_or_default(),
                    js_sys::Date::now() as i64,
                )
                .await?,
            ),
            "telegram_set_sticker_pack_installed" => json(
                client
                    .set_sticker_pack_installed(
                        &text(args, "id")?,
                        &text(args, "setId")?,
                        flag(args, "installed"),
                    )
                    .await?,
            ),
            "telegram_send_sticker" => json(
                client
                    .send_sticker(
                        &text(args, "id")?,
                        &text(args, "chatId")?,
                        decoded(args, "sticker")?,
                        optional_text(args, "replyTo"),
                        &decoded(args, "options").unwrap_or_default(),
                    )
                    .await?,
            ),
            "telegram_mark_read" => {
                let ids = texts(args, "messageIds");
                json(
                    client
                        .mark_read(&text(args, "id")?, &text(args, "chatId")?, &ids)
                        .await?,
                )
            }
            // People, stories and groups (crates/telegram/src/people.rs).
            "telegram_find_people" => json(
                client
                    .find_people(&text(args, "id")?, &text(args, "query")?)
                    .await?,
            ),
            "telegram_person" => json(
                client
                    .person(&text(args, "id")?, &text(args, "user")?)
                    .await?,
            ),
            "telegram_person_of_chat" => json(
                client
                    .person_of_chat(&text(args, "id")?, &text(args, "chatId")?)
                    .await?,
            ),
            "telegram_relate" => json(
                client
                    .relate(
                        &text(args, "id")?,
                        &text(args, "user")?,
                        decoded(args, "action")?,
                    )
                    .await?,
            ),
            // Telegram has no friend requests.
            "telegram_people_asking" => json(Vec::<()>::new()),
            "telegram_person_chat" => json(
                client
                    .person_chat(&text(args, "id")?, &text(args, "user")?)
                    .await?,
            ),
            "telegram_match_contacts" => json(
                client
                    .match_contacts(&text(args, "id")?, &decoded::<Vec<_>>(args, "contacts")?)
                    .await?,
            ),
            "telegram_profile_photos" => json(
                client
                    .profile_photos(
                        &text(args, "id")?,
                        &text(args, "user")?,
                        optional_text(args, "from"),
                    )
                    .await?,
            ),
            "telegram_chat_photos" => json(
                client
                    .chat_photos(
                        &text(args, "id")?,
                        &text(args, "chatId")?,
                        optional_text(args, "from"),
                    )
                    .await?,
            ),
            "telegram_add_own_photo" => json(
                client
                    .add_own_photo(&text(args, "id")?, decoded(args, "upload")?)
                    .await?,
            ),
            "telegram_set_own_photo" => json(
                client
                    .set_own_photo(&text(args, "id")?, &text(args, "photo")?)
                    .await?,
            ),
            "telegram_delete_own_photo" => json(
                client
                    .delete_own_photo(&text(args, "id")?, &text(args, "photo")?)
                    .await?,
            ),
            "telegram_add_chat_photo" => json(
                client
                    .add_chat_photo(
                        &text(args, "id")?,
                        &text(args, "chatId")?,
                        decoded(args, "upload")?,
                    )
                    .await?,
            ),
            "telegram_delete_chat_photo" => json(
                client
                    .delete_chat_photo(
                        &text(args, "id")?,
                        &text(args, "chatId")?,
                        &text(args, "photo")?,
                    )
                    .await?,
            ),
            "telegram_group_members" => json(
                client
                    .group_members(
                        &text(args, "id")?,
                        &text(args, "chatId")?,
                        optional_text(args, "from"),
                    )
                    .await?,
            ),
            "telegram_own_bio" => json(client.own_bio(&text(args, "id")?).await?),
            "telegram_own_bio_now" => json(client.own_bio_now(&text(args, "id")?).await?),
            "telegram_set_own_bio" => json(
                client
                    .set_own_bio(&text(args, "id")?, &text(args, "text")?)
                    .await?,
            ),
            "telegram_story_authors" => json(client.story_authors(&text(args, "id")?).await?),
            "telegram_stories" => json(
                client
                    .stories(&text(args, "id")?, &text(args, "user")?)
                    .await?,
            ),
            "telegram_reply_to_story" => json(
                client
                    .reply_to_story(
                        &text(args, "id")?,
                        &text(args, "user")?,
                        &text(args, "story")?,
                        &text(args, "text")?,
                    )
                    .await?,
            ),
            "telegram_react_to_story" => json(
                client
                    .react_to_story(
                        &text(args, "id")?,
                        &text(args, "user")?,
                        &text(args, "story")?,
                        &text(args, "emoji")?,
                    )
                    .await?,
            ),
            "telegram_posts" => json(
                client
                    .posts(
                        &text(args, "id")?,
                        &text(args, "user")?,
                        optional_text(args, "from"),
                    )
                    .await?,
            ),
            "telegram_own_user_id" => json(client.own_user_id(&text(args, "id")?).await?),
            "telegram_create_group" => json(
                client
                    .create_group(
                        &text(args, "id")?,
                        &text(args, "title")?,
                        &decoded::<Vec<String>>(args, "members")?,
                    )
                    .await?,
            ),
            "telegram_leave_group" => json(
                client
                    .leave_group(&text(args, "id")?, &text(args, "chatId")?)
                    .await?,
            ),
            "telegram_delete_group" => json(
                client
                    .delete_group(&text(args, "id")?, &text(args, "chatId")?)
                    .await?,
            ),
            "later" | "later_change" | "later_due" => later(command, args).await,
            "telegram_chat_previews" => json(client.chat_previews(&text(args, "id")?).await?),
            "telegram_logout" => json(client.logout(&text(args, "id")?).await?),
            // The browser's Web Push subscription for the account, or none to
            // forget it (docs/plans/web-push.md).
            "telegram_set_push_address" => json(
                client
                    .set_push_address(
                        &text(args, "id")?,
                        decoded::<Option<crm_chat_telegram::PushAddress>>(args, "address")?,
                    )
                    .await?,
            ),
            "telegram_restore" => json(
                client
                    .restore(api_id(args)?, &text(args, "apiHash")?)
                    .await?,
            ),
            _ => on_trait(command, args).await,
        }
    }

    /// What Telegram answers through its trait, as the desktop's dispatcher
    /// does (`crm_chat_network::commands`).
    async fn on_trait(command: &str, args: &Value) -> Result<String, String> {
        let telegram = crm_chat_telegram::Telegram::new(client()?, 0, "");
        let known = command.strip_prefix("telegram_").zip(args.as_object());
        if let Some((command, args)) = known {
            let answer = crm_chat_network::commands::answer(&telegram, command, args).await;
            if let Some(answer) = answer {
                return json(answer?);
            }
        }
        Err(format!("unknown command {command}"))
    }

    /// One desktop-shell command. `args` is a JSON object string. Resolves
    /// to the command's result as a JS value, rejects with an error string.
    #[wasm_bindgen]
    pub fn invoke(command: String, args: String) -> js_sys::Promise {
        // A panic rejects this call with wasm-bindgen's PanicError; the
        // module stays usable, so the call is treated as unwind safe.
        wasm_bindgen_futures::future_to_promise(AssertUnwindSafe(async move {
            let args: Value =
                serde_json::from_str(&args).map_err(|_| JsValue::from_str("REQUEST_FAILED"))?;
            let result = run(&command, &args)
                .await
                .map_err(|error| JsValue::from_str(&error))?;
            js_sys::JSON::parse(&result)
        }))
    }

    /// Wakes the receive loop: pre.js calls this on every event of TDLib's
    /// WebSockets (data in, open, close), so incoming data is read at once
    /// rather than at the loop's next timeout.
    #[wasm_bindgen]
    pub fn socket_activity() {
        crm_chat_telegram::socket_activity();
    }
}

fn main() {}
