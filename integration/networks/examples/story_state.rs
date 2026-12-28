//! What Telegram has for stories on an account, read only: the reactions it
//! offers for someone's story, and whether a story of its own is up.
//!
//! ```text
//! cargo run -p crm-chat-integration-networks --example story_state -- ACCOUNT...
//! ```

use std::time::Duration;

use anyhow::{anyhow, bail, ensure, Result};
use crm_chat_core::Connection;
use crm_chat_integration_networks::config::default_root;
use crm_chat_integration_networks::registry::telegram_network;
use crm_chat_network::Network as _;

#[tokio::main]
async fn main() -> Result<()> {
    let accounts: Vec<String> = std::env::args().skip(1).collect();
    ensure!(!accounts.is_empty(), "ACCOUNT...");
    for account in accounts {
        let net = telegram_network(&default_root().join("telegram").join(&account))?;
        let read = look(&net).await;
        net.close().await;
        let (offered, up) = read?;
        println!("{account}: offered {offered:?}, a story of its own up: {up}");
    }
    Ok(())
}

async fn look(net: &crm_chat_telegram::Telegram) -> Result<(Vec<String>, bool)> {
    let known = net.restore().await?;
    let id = &known.first().ok_or_else(|| anyhow!("no account"))?.id;
    for _ in 0..90 {
        if net.connection(id).await? == Connection::Ready {
            let client = net.client();
            let offered = client.test_story_reactions(id).await;
            let up = client.test_story_up(id).await;
            return Ok((
                offered.map_err(|error| anyhow!(error))?,
                up.map_err(|error| anyhow!(error))?.is_some(),
            ));
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    bail!("not connected")
}
