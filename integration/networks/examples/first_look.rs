//! An account's first start on a new build, and two accounts that never wrote
//! to each other brought together:
//!
//! ```text
//! cargo run -p crm-chat-integration-networks --example first_look -- NETWORK look ACCOUNT...
//! cargo run -p crm-chat-integration-networks --example first_look -- NETWORK meet
//! ```
//!
//! - `look` only reads: what each account has, as numbers. Names, texts and
//!   ids are not printed.
//! - `meet`: A writes one line to B, B lets A in and answers. Both are named by
//!   `network-half.json`.

use std::time::Duration;

use anyhow::{anyhow, bail, ensure, Context as _, Result};
use crm_chat_core::{ChatPreview, Connection, LiveEvent, SendOptions};
use crm_chat_integration_networks::config::{default_root, Config};
use crm_chat_integration_networks::hands::address;
use crm_chat_integration_networks::registry::{registry, Entry};
use crm_chat_network::Network;

/// How long a line may take from one to the other.
const HEARD: usize = 40;

#[tokio::main]
async fn main() -> Result<()> {
    crm_chat_integration_networks::logs::start();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [network, what, accounts @ ..] = args.as_slice() else {
        bail!("NETWORK (look ACCOUNT... | meet)");
    };
    let entry = registry()
        .into_iter()
        .find(|entry| entry.name == network)
        .ok_or_else(|| anyhow!("no network {network}"))?;
    match what.as_str() {
        "look" => {
            for (place, account) in accounts.iter().enumerate() {
                println!("== account {}", place + 1);
                let net = (entry.open)(default_root().join(network).join(account)).await?;
                let read = look(net.as_ref()).await;
                net.close().await;
                read?;
                pause(5).await;
            }
            Ok(())
        }
        "meet" => meet(&entry).await,
        other => bail!("look or meet, not {other}"),
    }
}

async fn pause(seconds: u64) {
    tokio::time::sleep(Duration::from_secs(seconds)).await;
}

/// The account's id, once it is connected and has what waited for it.
async fn connected(net: &dyn Network) -> Result<String> {
    let known = net.restore().await?;
    let id = known.first().ok_or_else(|| anyhow!("no account"))?;
    let id = id.id.clone();
    for _ in 0..90 {
        if net.connection(&id).await? == Connection::Ready {
            return Ok(id);
        }
        pause(1).await;
    }
    bail!("not connected: {:?}", net.connection(&id).await?)
}

fn count<T>(name: &str, read: crm_chat_network::Result<Vec<T>>) {
    match read {
        Ok(list) => println!("{name}: {}", list.len()),
        Err(error) => println!("{name}: not read: {error}"),
    }
}

async fn look(net: &dyn Network) -> Result<()> {
    let id = connected(net).await?;
    println!("connected");
    // What the devices share is read after the connection is there.
    pause(15).await;
    let rows = net.chat_previews(&id).await?;
    let of = |is: fn(&ChatPreview) -> bool| rows.iter().filter(|row| is(row)).count();
    println!(
        "chats: {} (groups and channels {}, archived {}, muted {}, pinned {}, unread {}, with a timer {})",
        rows.len(),
        of(|row| row.kind != crm_chat_core::ChatKind::Dialog),
        of(|row| row.archived),
        of(|row| row.muted),
        of(|row| row.pinned),
        of(|row| row.unread > 0),
        of(|row| row.auto_delete > 0),
    );
    let mut messages = 0;
    for row in &rows {
        messages += net.messages(&id, &row.id, None).await?.len();
    }
    println!("newest messages of them all: {messages}");
    for event in net.updates(&id, true).await? {
        if let LiveEvent::Folders { folders } = event {
            println!("folders: {}", folders.len());
        }
    }
    if let Some(requests) = net.requests() {
        count("requests", requests.message_requests(&id).await);
    }
    if let Some(devices) = net.device_list() {
        count(
            "devices",
            devices.devices(&id).await.map(|list| list.devices),
        );
    }
    if let Some(profile) = net.own_profile() {
        match profile.own_details(&id).await {
            Ok(own) => println!(
                "own name: {}, username: {}",
                !own.name.is_empty(),
                !own.username.is_empty()
            ),
            Err(error) => println!("own details: not read: {error}"),
        }
    }
    if let Some(bio) = net.bio() {
        match bio.own_bio_now(&id).await {
            Ok(own) => println!("bio: {} letters", own.text.chars().count()),
            Err(error) => println!("bio: not read: {error}"),
        }
    }
    if let Some(list) = net.blocked_list() {
        match list.blocked(&id, None).await {
            Ok(page) => println!("blocked: {}", page.blocked.len()),
            Err(error) => println!("blocked: not read: {error}"),
        }
    }
    if let Some(stories) = net.story_feed() {
        count("people with stories", stories.story_authors(&id).await);
    }
    if let Some(stickers) = net.stickers() {
        count("sticker packs", stickers.sticker_packs(&id).await);
    }
    Ok(())
}

/// Waits for `text` of the other side in `chat`.
async fn hears(net: &dyn Network, id: &str, chat: &str, text: &str) -> Result<()> {
    for _ in 0..HEARD {
        pause(1).await;
        // There is no such chat before the first line.
        let Ok(history) = net.messages(id, chat, None).await else {
            continue;
        };
        if history.iter().any(|one| !one.outgoing && one.text == text) {
            return Ok(());
        }
    }
    bail!("it did not arrive")
}

async fn meet(entry: &Entry) -> Result<()> {
    let dir = default_root().join(entry.name);
    let config = Config::load(&dir)?;
    let direct = config
        .direct
        .get("plain")
        .context("no chat is configured")?;
    let a = (entry.open)(dir.join(&config.accounts.a)).await?;
    let b = (entry.open)(dir.join(&config.accounts.b)).await?;
    let done = met(a.as_ref(), b.as_ref(), &direct.a, &direct.b, &config).await;
    a.close().await;
    b.close().await;
    done
}

async fn met(
    a: &dyn Network,
    b: &dyn Network,
    a_chat: &str,
    b_chat: &str,
    config: &Config,
) -> Result<()> {
    let (a_id, b_id) = (connected(a).await?, connected(b).await?);
    pause(10).await;
    let people = a.people().ok_or_else(|| anyhow!("no people"))?;
    let row = people.person_chat(&a_id, address(a_chat)).await?;
    ensure!(row.id == a_chat, "A's chat with B is another");
    let options = SendOptions::default();
    a.send_message(&a_id, a_chat, "Hello from A", None, &options)
        .await
        .context("A writes")?;
    println!("A wrote");
    hears(b, &b_id, b_chat, "Hello from A").await.context("B")?;
    let requests = b.requests().ok_or_else(|| anyhow!("no requests"))?;
    let asks = requests.message_requests(&b_id).await?;
    let asked = asks.iter().any(|row| row.id == b_chat);
    println!("B has it; A asks to be let in: {asked}");
    pause(3).await;
    if asked {
        requests
            .answer_request(&b_id, b_chat, true)
            .await
            .context("B lets A in")?;
        pause(2).await;
    }
    b.send_message(&b_id, b_chat, "Hello from B", None, &options)
        .await
        .context("B answers")?;
    hears(a, &a_id, a_chat, "Hello from B").await.context("A")?;
    println!("A has B's answer");
    pause(8).await;
    let listed = a.chat_previews(&a_id).await?;
    let row = listed.iter().find(|row| row.id == a_chat);
    let row = row.ok_or_else(|| anyhow!("A does not list B"))?;
    let named = config.names.get("b").is_some_and(|name| *name == row.title);
    println!("A shows B by the configured name: {named}");
    let listed = b.chat_previews(&b_id).await?;
    println!("B lists A: {}", listed.iter().any(|row| row.id == b_chat));
    Ok(())
}
