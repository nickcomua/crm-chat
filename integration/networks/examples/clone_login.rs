//! Logs a Telegram account in again from its own session, live
//! (crates/telegram's `clone.rs`):
//!
//! ```text
//! TG_ID=… TG_HASH=… cargo run -p crm-chat-integration-networks --example clone_login -- ROOT ACCOUNT
//! ```
//!
//! ROOT holds the account's folder, or a link to it: the switch renames the
//! link, so the folder itself stays where it is. The new session is a real
//! one on the account, and its folder stays in ROOT.

use std::time::Duration;

use anyhow::{anyhow, Result};
use crm_chat_core::AuthStep;

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [root, id] = args.as_slice() else {
        return Err(anyhow!("ROOT ACCOUNT"));
    };
    let api_id: i32 = std::env::var("TG_ID")?.parse()?;
    let api_hash = std::env::var("TG_HASH")?;
    let text = |error: String| anyhow!(error);
    let client = crm_chat_telegram::Client::open(root.into()).map_err(text)?;
    let before = client.restore(api_id, &api_hash).await.map_err(text)?;
    println!("restored {}", before.len());
    let application = client.session_application(id).await.map_err(text)?;
    println!("the session's application: {application}");
    let start = std::time::Instant::now();
    let step = client.clone_login(id, api_id, &api_hash).await;
    match step.map_err(text)? {
        AuthStep::Authorized { account } => {
            let took = start.elapsed().as_secs();
            println!("switched in {took} s; {} chats", account.chats.len());
            println!("same id: {}", account.id == *id);
        }
        AuthStep::Password { .. } => {
            client.clone_cancel(id).await.map_err(text)?;
            return Err(anyhow!("the account has a password; given up"));
        }
        _ => return Err(anyhow!("an unexpected step")),
    }
    tokio::time::sleep(Duration::from_secs(5)).await;
    let account = client.load_account(id).await.map_err(text)?;
    println!("{} chats after five seconds", account.chats.len());
    client.close().await;
    Ok(())
}
