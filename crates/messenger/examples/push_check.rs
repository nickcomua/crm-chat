//! Push check: what messenger's pushes carry, seen without a phone.
//!
//! ```text
//! cargo run -p crm-chat-messenger --example push_check -- register ADDRESS_JSON ACCOUNT
//! cargo run -p crm-chat-messenger --example push_check -- send ACCOUNT CHAT_TITLE_OR_ID TEXT
//! ```
//!
//! `register` gives test account `ACCOUNT` (under
//! `~/.local/share/crm-chat-dev/messenger/`) the Web Push address in
//! `ADDRESS_JSON` (`{"endpoint","p256dh","auth"}`, as a push receiver on
//! this machine made it) and disconnects, so the account is offline when
//! its pushes come. `send` writes `TEXT` from `ACCOUNT` to its chat titled
//! `CHAT_TITLE`. Each opens only its one account (a folder of links).
//! Prints no message contents.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use crm_chat_core::{Connection, WebPushAddress};
use crm_chat_messenger::page::Accounts;

fn data_home() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").expect("HOME is set")).join(".local/share")
        })
}

/// A folder holding only `account`, so `restore` opens just that one.
fn only(account: &str) -> PathBuf {
    let real = data_home().join("crm-chat-dev/messenger").join(account);
    let root = std::env::temp_dir().join(format!(
        "crm-chat-push-check-messenger-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&root).expect("a temporary folder");
    std::os::unix::fs::symlink(&real, root.join(account)).expect("a link to the account");
    root
}

async fn ready(accounts: &Accounts, account: &str) -> Result<(), String> {
    let start = Instant::now();
    loop {
        match accounts.connection(account).await? {
            Connection::Ready => return Ok(()),
            state if start.elapsed() > Duration::from_secs(60) => {
                return Err(format!("not ready after a minute: {state:?}"))
            }
            _ => tokio::time::sleep(Duration::from_millis(250)).await,
        }
    }
}

#[tokio::main]
async fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["register", file, account] => {
            let text = std::fs::read_to_string(file).map_err(|e| e.to_string())?;
            let value: serde_json::Value =
                serde_json::from_str(&text).map_err(|e| e.to_string())?;
            let field = |name: &str| {
                value[name]
                    .as_str()
                    .map(str::to_owned)
                    .ok_or(format!("no {name}"))
            };
            let address = WebPushAddress {
                endpoint: field("endpoint")?,
                p256dh: field("p256dh")?,
                auth: field("auth")?,
            };
            let root = only(account);
            let accounts = Accounts::new(&root, crm_chat_messenger::ReceiptPolicy::None);
            accounts.restore().await?;
            ready(&accounts, account).await?;
            let result = accounts
                .set_push_address(account, Some(address.into()))
                .await;
            accounts.close().await;
            let _ = std::fs::remove_dir_all(&root);
            result?;
            println!("push check: registered");
        }
        ["send", account, title, text] => {
            let root = only(account);
            let accounts = Accounts::new(&root, crm_chat_messenger::ReceiptPolicy::None);
            accounts.restore().await?;
            ready(&accounts, account).await?;
            // A chat id as `chats` and network-half.json name it (`b:m:…`),
            // for a chat the list does not show, or a title.
            let chat_id = if title.starts_with(&format!("{account}:")) {
                (*title).to_owned()
            } else {
                let chats = accounts.chat_previews(account).await?;
                chats
                    .iter()
                    .find(|chat| chat.title == *title)
                    .ok_or("no chat with that title")?
                    .id
                    .clone()
            };
            accounts.send_message(account, &chat_id, text, None).await?;
            println!(
                "push check: sent at {} ms",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_millis()
            );
            accounts.close().await;
            let _ = std::fs::remove_dir_all(&root);
        }
        ["chats", account] => {
            let root = only(account);
            let accounts = Accounts::new(&root, crm_chat_messenger::ReceiptPolicy::None);
            accounts.restore().await?;
            ready(&accounts, account).await?;
            for chat in accounts.chat_previews(account).await? {
                println!("{}", chat.title);
            }
            accounts.close().await;
            let _ = std::fs::remove_dir_all(&root);
        }
        _ => {
            return Err(
                "usage: push_check register ADDRESS_JSON ACCOUNT | send ACCOUNT CHAT_TITLE TEXT"
                    .into(),
            )
        }
    }
    Ok(())
}
