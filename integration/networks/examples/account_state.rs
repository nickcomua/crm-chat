//! What a run may leave changed on an account besides messages: its name,
//! bio, privacy, blocked people, the timer of new chats, its own stories,
//! its chats (muted, pinned, archived, timer, folders) and the groups a run
//! made. Noted before a run, compared after it. `tidy` alone changes something:
//! groups that came since and that the account is out of again go from its own
//! list, as a taken down group stays there on some networks (WhatsApp).
//!
//! ```text
//! cargo run -p crm-chat-integration-networks --example account_state -- NETWORK ACCOUNT (save | compare | tidy) FILE
//! ```
//!
//! What it read is written to `FILE` alone. Printed are the names of the
//! parts, how many of each there are, and which are different.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::time::Duration;

use anyhow::{anyhow, bail, ensure, Context as _, Result};
use crm_chat_core::{ChatKind, ChatPreview, Connection, LiveEvent};
use crm_chat_integration_networks::config::default_root;
use crm_chat_integration_networks::groups::is_made_title;
use crm_chat_network::Network;
use serde::Serialize;
use serde_json::{json, Value};

type State = BTreeMap<String, Value>;

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [network, account, command, file] = args.as_slice() else {
        bail!("NETWORK ACCOUNT (save | compare | tidy) FILE");
    };
    let before: Option<State> = match command.as_str() {
        "save" => None,
        "compare" | "tidy" => Some(serde_json::from_slice(&std::fs::read(file)?)?),
        other => bail!("save, compare or tidy, not {other}"),
    };
    let entry = crm_chat_integration_networks::registry::registry()
        .into_iter()
        .find(|entry| entry.name == network)
        .ok_or_else(|| anyhow!("no network {network}"))?;
    let net = (entry.open)(default_root().join(network).join(account)).await?;
    let read = state(net.as_ref()).await;
    if let (Some(before), "tidy", Ok(now)) = (&before, command.as_str(), &read) {
        let done = tidy(net.as_ref(), before, now).await;
        net.close().await;
        return done;
    }
    net.close().await;
    let now = read?;
    for (part, value) in &now {
        match (value.get("notRead"), value.as_array(), value.as_object()) {
            (Some(why), ..) => println!("{part}: not read: {why}"),
            (_, Some(list), _) => println!("{part}: {}", list.len()),
            (_, _, Some(map)) => println!("{part}: {}", map.len()),
            _ => println!("{part}: read"),
        }
    }
    let Some(before) = before else {
        let mut out = std::fs::OpenOptions::new();
        out.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut out, 0o600);
        out.open(file)
            .with_context(|| format!("{file} is not written over"))?
            .write_all(&serde_json::to_vec_pretty(&now)?)?;
        println!("saved");
        return Ok(());
    };
    let mut changed = Vec::new();
    for (part, value) in &now {
        let old = before.get(part).unwrap_or(&Value::Null);
        if old == value {
            continue;
        }
        changed.push(match (old.as_object(), value.as_object()) {
            // Which fields; a chat's id is not told, only how many.
            (Some(old), Some(new)) if part == "chats" => {
                let came = new.keys().filter(|id| !old.contains_key(*id)).count();
                let went = old.keys().filter(|id| !new.contains_key(*id)).count();
                let other = new
                    .iter()
                    .filter(|(id, row)| old.get(*id).is_some_and(|before| before != *row))
                    .count();
                format!("chats ({came} came, {went} went, {other} different)")
            }
            _ => part.clone(),
        });
    }
    println!("changed: {changed:?}");
    Ok(())
}

/// Takes groups that came since `before` off the account's list, if it is
/// not in them any more.
async fn tidy(net: &dyn Network, before: &State, now: &State) -> Result<()> {
    let joining = net.joining().ok_or_else(|| anyhow!("no join"))?;
    let chats = net.delete_chats().ok_or_else(|| anyhow!("no deleteChat"))?;
    let known = net.restore().await?;
    let id = &known.first().ok_or_else(|| anyhow!("no account"))?.id;
    let old = before["chats"].as_object().context("no chats noted")?;
    for (chat, row) in now["chats"].as_object().into_iter().flatten() {
        if old.contains_key(chat) || row["kind"] != json!(ChatKind::Group) {
            continue;
        }
        if joining.membership(id, chat).await?.member {
            println!("{}: still in it, left alone", row["title"]);
            continue;
        }
        chats.delete_chat(id, chat, false).await?;
        println!("{}: off the list", row["title"]);
    }
    Ok(())
}

/// A part as it is, or why the network does not say.
fn part<T: Serialize>(read: crm_chat_network::Result<T>) -> Value {
    match read {
        Ok(value) => json!(value),
        Err(error) => json!({ "notRead": error.to_string() }),
    }
}

async fn state(net: &dyn Network) -> Result<State> {
    let known = net.restore().await?;
    let id = known.first().ok_or_else(|| anyhow!("no account"))?;
    let id = id.id.clone();
    for _ in 0..60 {
        if net.connection(&id).await? == Connection::Ready {
            break;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    let connection = net.connection(&id).await?;
    ensure!(connection == Connection::Ready, "not connected");
    // The list comes in pieces: read until it stays as long.
    let mut rows = net.chat_previews(&id).await?;
    loop {
        tokio::time::sleep(Duration::from_secs(5)).await;
        let again = net.chat_previews(&id).await?;
        let same = again.len() == rows.len();
        rows = again;
        if same {
            break;
        }
    }
    let mut state = State::new();
    let mut note = |name: &str, value: Value| state.insert(name.to_owned(), value);
    note("chats", chats(&rows));
    let made = rows.iter().filter(|row| is_made_title(&row.title));
    note(
        "made",
        json!(made.map(|row| &row.title).collect::<Vec<_>>()),
    );
    for event in net.updates(&id, true).await? {
        if let LiveEvent::Folders { folders } = event {
            note("folders", json!(folders));
        }
    }
    if let Some(privacy) = net.privacy_rules() {
        note("privacy", part(privacy.privacy(&id).await));
    }
    if let Some(auto) = net.auto_delete().filter(|auto| auto.new_chats()) {
        note("newChatTimer", part(auto.new_chat_timer(&id).await));
    }
    if let Some(bio) = net.bio() {
        let text = bio.own_bio_now(&id).await;
        note("bio", part(text.map(|bio| bio.text)));
    }
    if let Some(profile) = net.own_profile() {
        note("details", part(profile.own_details(&id).await));
    }
    if let Some(list) = net.blocked_list() {
        note("blocked", part(list.blocked(&id, None).await));
    }
    Ok(state)
}

/// What a person chose for each chat, by its id.
fn chats(rows: &[ChatPreview]) -> Value {
    let row = |row: &ChatPreview| {
        let chosen = json!({"title": row.title, "kind": row.kind, "muted": row.muted, "pinned": row.pinned,
            "archived": row.archived, "autoDelete": row.auto_delete, "folders": row.folders});
        (row.id.clone(), chosen)
    };
    Value::Object(rows.iter().map(row).collect())
}
