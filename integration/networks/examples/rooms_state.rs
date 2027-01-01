//! What `scenarios/rooms.feature`, `live-only/rooms.feature`, `rights.feature` and
//! `service-lines.feature` may leave changed on A outside the groups they
//! make: noted before a run, compared after it. It only reads:
//!
//! ```text
//! cargo run -p crm-chat-integration-networks --example rooms_state -- NETWORK ACCOUNT (save | compare) FILE
//! ```
//!
//! What it read is written to `FILE` alone. Printed are the names of what is
//! different, the test folders and the titles of groups a run made.

use std::io::Write as _;
use std::time::Duration;

use anyhow::{anyhow, bail, ensure, Context as _, Result};
use crm_chat_core::{ChatKind, Connection, LiveEvent};
use crm_chat_integration_networks::config::{default_root, Config};
use crm_chat_integration_networks::groups::is_made_title;
use serde_json::{json, Value};

const FOLDERS: [&str; 4] = ["Own folder", "Folder one", "Folder two", "Shared one"];
const CHANNEL: &str = "Test channel";

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [network, account, command, file] = args.as_slice() else {
        bail!("NETWORK ACCOUNT (save | compare) FILE");
    };
    let before: Option<Value> = match command.as_str() {
        "save" => None,
        "compare" => Some(serde_json::from_slice(&std::fs::read(file)?)?),
        other => bail!("save or compare, not {other}"),
    };
    let dir = default_root().join(network);
    let config = Config::load(&dir)?;
    let direct = config
        .direct
        .get("plain")
        .or_else(|| config.direct.values().next())
        .ok_or_else(|| anyhow!("no private chat is configured"))?
        .a
        .clone();
    let entry = crm_chat_integration_networks::registry::registry()
        .into_iter()
        .find(|entry| entry.name == network)
        .ok_or_else(|| anyhow!("no network {network}"))?;
    let net = (entry.open)(dir.join(account)).await?;
    let read = state(net.as_ref(), &direct, &config.alias(CHANNEL)).await;
    net.close().await;
    let now = read?;

    let titled = |state: &Value| {
        state["folders"].as_array().is_some_and(|folders| {
            let title = |folder: &Value| folder["title"].as_str().map(str::to_owned);
            let mut titles = folders.iter().filter_map(title);
            titles.any(|title| FOLDERS.contains(&title.as_str()))
        })
    };
    println!("a folder called one of {FOLDERS:?}: {}", titled(&now));
    println!("groups and channels a run made: {}", now["made"]);
    println!("B is pinned: {}", now["bPinned"]);
    match before {
        None => {
            let mut out = std::fs::OpenOptions::new();
            out.write(true).create_new(true);
            #[cfg(unix)]
            std::os::unix::fs::OpenOptionsExt::mode(&mut out, 0o600);
            out.open(file)
                .with_context(|| format!("{file} is not written over"))?
                .write_all(&serde_json::to_vec_pretty(&now)?)?;
            println!("saved");
        }
        Some(before) => {
            let known = now.as_object().into_iter().flatten();
            let changed: Vec<&String> = known
                .filter(|(name, value)| before[name.as_str()] != **value)
                .map(|(name, _)| name)
                .collect();
            println!("changed: {changed:?}");
        }
    }
    Ok(())
}

async fn state(net: &dyn crm_chat_network::Network, direct: &str, channel: &str) -> Result<Value> {
    let known = net.restore().await?;
    let id = known
        .first()
        .ok_or_else(|| anyhow!("no account"))?
        .id
        .clone();
    for _ in 0..60 {
        if net.connection(&id).await? == Connection::Ready {
            break;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    ensure!(
        net.connection(&id).await? == Connection::Ready,
        "not connected"
    );
    // The list comes in pieces: read until it stays as long.
    let mut rows = net.chat_previews(&id).await?;
    loop {
        tokio::time::sleep(Duration::from_secs(3)).await;
        let again = net.chat_previews(&id).await?;
        let same = again.len() == rows.len() && !again.is_empty();
        rows = again;
        if same {
            break;
        }
    }
    let mut folders = Value::Null;
    for event in net.updates(&id, true).await? {
        if let LiveEvent::Folders { folders: told } = event {
            folders = serde_json::to_value(told)?;
        }
    }
    // Not told is not the same as none.
    ensure!(!folders.is_null(), "the network told no folders");

    let row = rows
        .iter()
        .find(|row| row.id == direct)
        .ok_or_else(|| anyhow!("the chat with B is not in the list"))?;
    let mut pinned: Vec<_> = rows.iter().filter(|row| row.pinned).collect();
    pinned.sort_by_key(|row| {
        let order = row.order.parse::<i128>().unwrap_or(0);
        (row.archived, std::cmp::Reverse(order))
    });
    let pinned: Vec<_> = pinned.iter().map(|row| (&row.id, row.archived)).collect();
    let made: Vec<_> = rows
        .iter()
        .filter(|row| matches!(row.kind, ChatKind::Group | ChatKind::Channel))
        .filter(|row| is_made_title(&row.title))
        .map(|row| &row.title)
        .collect();
    let b = net
        .people()
        .ok_or_else(|| anyhow!("the network has no people"))?
        .person_of_chat(&id, direct)
        .await?
        .ok_or_else(|| anyhow!("the network does not say who B is"))?;
    let notes = net
        .person_notes()
        .ok_or_else(|| anyhow!("the network has no notes on people"))?;
    // The first answer may be what the client kept from its last run.
    notes.person_note(&id, &b.user).await?;
    tokio::time::sleep(Duration::from_secs(10)).await;
    let note = notes.person_note(&id, &b.user).await?;
    let message = net
        .message_pins()
        .ok_or_else(|| anyhow!("the network has no pinMessages"))?
        .pinned_message(&id, direct)
        .await?
        .map(|message| message.id);
    let role = match rows.iter().find(|row| row.title == channel) {
        Some(row) => {
            let members = net
                .members_of()
                .ok_or_else(|| anyhow!("the network has no members"))?;
            serde_json::to_value(members.own_role(&id, &row.id).await?)?
        }
        None => json!("not in the list"),
    };
    Ok(json!({
        "folders": folders,
        "note": note,
        "pinnedChats": pinned,
        "bPinned": row.pinned,
        "autoDelete": row.auto_delete,
        "pinnedMessage": message,
        "testChannel": role,
        "made": made,
    }))
}
