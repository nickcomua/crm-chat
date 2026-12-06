//! The web shell's Telegram client. It is `crm_chat_telegram::Client`, the
//! same code the desktop shell runs, compiled to wasm32-unknown-emscripten
//! with TDLib linked into the module.
//!
//! The API is the desktop shell's Tauri commands: `invoke(command, args)`
//! takes the same command names and camelCase arguments and resolves to the
//! same JSON, so `web/src/telegram.ts` has one code path for both shells.
//! Errors reject with the same strings.
//!
//! The host mounts IndexedDB at [`DATABASE_ROOT`] before the first call and
//! saves it with `set_receive_paused(true)` around the copy.

#[cfg(target_os = "emscripten")]
mod web {
    use std::cell::OnceCell;
    use std::panic::AssertUnwindSafe;
    use std::rc::Rc;

    use crm_chat_telegram::Client;
    use serde::Serialize;
    use serde_json::Value;
    use wasm_bindgen::prelude::*;

    /// TDLib's databases, one directory per account. The host mounts IDBFS here.
    pub const DATABASE_ROOT: &str = "/tdlib";

    thread_local! {
        static CLIENT: OnceCell<Rc<Client>> = const { OnceCell::new() };
    }

    fn client() -> Result<Rc<Client>, String> {
        CLIENT.with(|cell| {
            if let Some(client) = cell.get() {
                return Ok(Rc::clone(client));
            }
            let client = Rc::new(Client::open(DATABASE_ROOT.into())?);
            let _ = cell.set(Rc::clone(&client));
            Ok(client)
        })
    }

    fn text(args: &Value, key: &str) -> Result<String, String> {
        args.get(key)
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| format!("missing argument {key}"))
    }

    fn api_id(args: &Value) -> Result<i32, String> {
        text(args, "apiId")?
            .parse()
            .map_err(|_| "API_ID_INVALID".to_owned())
    }

    fn json<T: Serialize>(value: T) -> Result<String, String> {
        serde_json::to_string(&value).map_err(|_| "REQUEST_FAILED".to_owned())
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
                json(step?)
            }
            "telegram_submit_code" => json(
                client
                    .submit_code(&text(args, "id")?, &text(args, "code")?)
                    .await?,
            ),
            "telegram_submit_password" => json(
                client
                    .submit_password(&text(args, "id")?, &text(args, "password")?)
                    .await?,
            ),
            "telegram_poll" => json(client.poll(&text(args, "id")?).await?),
            "telegram_load_account" => json(client.load_account(&text(args, "id")?).await?),
            "telegram_messages" => {
                let before = args.get("before").and_then(Value::as_str);
                json(
                    client
                        .messages(&text(args, "id")?, &text(args, "chatId")?, before)
                        .await?,
                )
            }
            "telegram_chat_previews" => json(client.chat_previews(&text(args, "id")?).await?),
            "telegram_logout" => json(client.logout(&text(args, "id")?).await?),
            "telegram_restore" => json(
                client
                    .restore(api_id(args)?, &text(args, "apiHash")?)
                    .await?,
            ),
            _ => Err(format!("unknown command {command}")),
        }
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

    /// Pause TDLib (true) while the host copies the database into IndexedDB.
    #[wasm_bindgen]
    pub fn set_receive_paused(paused: bool) {
        crm_chat_telegram::set_receive_paused(paused);
    }

    /// The directory the host must mount IndexedDB at.
    #[wasm_bindgen]
    pub fn database_root() -> String {
        DATABASE_ROOT.to_owned()
    }
}

fn main() {}
