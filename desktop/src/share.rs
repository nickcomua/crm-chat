//! `across`: the commands that reach over networks (`crates/share`), for
//! messages forwarded to any chat and the app's own stickers. The page calls
//! `across` with the command's name and its arguments, here as in the
//! browser build.

use std::path::PathBuf;
use std::sync::Arc;

use crm_chat_network::{Error, Network, Result};
use serde_json::Value;
use tauri::Manager;

pub(crate) struct Shell(pub(crate) tauri::AppHandle);

impl crm_chat_share::Hub for Shell {
    /// A registered network, or Telegram's own client, whose commands
    /// `lib.rs` answers.
    fn network(&self, name: &str) -> Result<Arc<dyn Network>> {
        if let Some(network) = crate::dispatch::registry(&self.0).and_then(|all| all.get(name)) {
            return Ok(Arc::clone(network));
        }
        if name != crm_chat_core::Network::Telegram.as_str() {
            return Err(Error::unsupported(name));
        }
        let client = crate::client(&self.0)?;
        // Nothing here logs in, which is what the application is for.
        Ok(Arc::new(crm_chat_telegram::Telegram::new(client, 0, "")))
    }

    fn stickers(&self) -> Result<PathBuf> {
        self.0
            .path()
            .app_data_dir()
            .map(|data| data.join("stickers"))
            .map_err(|_| Error::new("could not resolve the app's data directory"))
    }
}

#[tauri::command]
pub(crate) async fn across(
    app: tauri::AppHandle,
    command: String,
    args: Value,
) -> std::result::Result<Value, String> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |time| time.as_millis() as i64);
    crate::on_heap(async move {
        crm_chat_share::run(&Shell(app), &command, args, now)
            .await
            .map_err(String::from)
    })
    .await
}
