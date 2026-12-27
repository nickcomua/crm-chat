//! One text from a test account to somebody who agreed to get it, and never
//! a second one:
//!
//! ```text
//! cargo run -p crm-chat-integration-networks --example send_once -- NETWORK ACCOUNT NOT_THIS_CHAT DONE_FILE TO_FILE TEXT
//! ```
//!
//! `TO_FILE` holds their username or the link to it, and nothing of it is
//! printed. `DONE_FILE` is made right before the text goes: while it is
//! there, nothing is sent, whatever became of the text. Nor is anything sent
//! to `NOT_THIS_CHAT` (the other test account), to somebody this account has
//! messages with, or before the network is connected.

use std::time::Duration;

use anyhow::{bail, ensure, Context, Result};
use crm_chat_core::{Connection, SendOptions};
use crm_chat_integration_networks::{config::default_root, registry::registry, world};

/// How long the network may take to say that the text arrived.
const ARRIVAL: Duration = Duration::from_secs(60);

/// What `found` calls itself, against what was asked for.
fn same(asked: &str, username: &str) -> bool {
    let asked = asked.trim().trim_start_matches('@');
    // A link says no name: the network answered whose it is.
    let link = asked.starts_with("https://");
    !username.is_empty() && (link || asked.eq_ignore_ascii_case(username))
}

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [network, account, other, done, to, text] = args.as_slice() else {
        bail!("NETWORK ACCOUNT NOT_THIS_CHAT DONE_FILE TO_FILE TEXT");
    };
    ensure!(!text.trim().is_empty(), "no text");
    ensure!(
        !std::path::Path::new(done).exists(),
        "REFUSED: the one text was sent already"
    );
    let to = std::fs::read_to_string(to).context("nobody to send it to")?;
    let entry = registry()
        .into_iter()
        .find(|entry| entry.name == network)
        .context("no such network")?;
    let net = (entry.open)(default_root().join(network).join(account)).await?;
    let accounts = net.restore().await?;
    let id = accounts.first().context("no account there")?.id.clone();
    world::ready(net.as_ref(), &id, world::CONNECT).await;
    let sent = async {
        let state = net.connection(&id).await?;
        ensure!(state == Connection::Ready, "REFUSED: {state:?}");
        let people = net.people().context("no people here")?;
        let found = people.find_people(&id, to.trim()).await?;
        let person = found.first().context("REFUSED: nobody has that name")?;
        ensure!(
            same(&to, &person.username),
            "REFUSED: somebody else was found"
        );
        let chat = people.person_chat(&id, &person.user).await?.id;
        ensure!(chat != *other, "REFUSED: that is the other test account");
        ensure!(
            net.messages(&id, &chat, None).await?.is_empty(),
            "REFUSED: there are messages with them"
        );
        // Only one can make it.
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(done)
            .context("REFUSED: the one text was sent already")?;
        println!("sending");
        net.send_message(&id, &chat, text, None, &SendOptions::default())
            .await?;
        let (mut said, mut left) = (String::new(), false);
        let end = tokio::time::Instant::now() + ARRIVAL;
        while tokio::time::Instant::now() < end {
            let page = net.messages(&id, &chat, None).await?;
            let own: Vec<_> = page.iter().filter(|one| one.outgoing).collect();
            let [one] = own[..] else {
                bail!("{} own messages there, not one", own.len());
            };
            left = one.sending.is_none();
            let rows = net.chat_previews(&id).await?;
            let row = rows.iter().find(|row| row.id == chat);
            let now = format!(
                "on its way: {:?}, receipt: {:?}",
                one.sending,
                row.map(|row| row.receipt)
            );
            if now != said {
                println!("{now}");
                said = now;
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        ensure!(
            left,
            "the text has not left: it may go when the account is opened again"
        );
        Ok(())
    }
    .await;
    net.close().await;
    sent
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_who_was_asked_for_gets_it() {
        assert!(super::same(" @Ada.42\n", "ada.42"));
        assert!(!super::same("ada.42", "ada.43"));
        assert!(!super::same("Ada", ""));
        assert!(super::same("https://signal.me/#eu/AAAA", "ada.42"));
        assert!(!super::same("https://signal.me/#eu/AAAA", ""));
    }
}
