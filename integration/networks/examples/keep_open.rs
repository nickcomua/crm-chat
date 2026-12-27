//! Keeps a test account open and says what comes in one private chat with
//! the other test account, for checks with a phone in somebody's hand:
//!
//! ```text
//! cargo run -p crm-chat-integration-networks --example keep_open -- NETWORK ACCOUNT CHAT_ID FILE
//! ```
//!
//! `CHAT_ID` may be `to:` and a file with somebody's username: they are looked
//! up once, and only that very username will do.
//!
//! Each line written to `FILE` is sent as one text; `/stop` ends it. Nothing
//! is marked read and nothing is downloaded. Ids are not printed.

use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{anyhow, ensure, Context, Result};
use crm_chat_core::{ChatPreview, LiveEvent, ReadMark, SendOptions};
use crm_chat_integration_networks::{config::default_root, registry::registry, world};
use crm_chat_network::Network;

/// The time of day, in UTC.
fn now() -> String {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    clock(since.map_or(0, |since| since.as_secs() as i64))
}

fn clock(at: i64) -> String {
    let day = at.rem_euclid(86_400);
    format!("{:02}:{:02}:{:02}", day / 3600, day / 60 % 60, day % 60)
}

fn say_row(row: &ChatPreview) {
    let read = match ReadMark::parse(&row.read_outbox) {
        ReadMark::Until(at) => format!("until {}", clock(at)),
        ReadMark::UpToId(_) => "up to a message".to_owned(),
        ReadMark::Unknown => "nothing known".to_owned(),
    };
    println!(
        "{} row: last {:?} of {}, receipt {:?}; the other side has read: {read}",
        now(),
        row.text,
        clock(i64::from(row.date)),
        row.receipt,
    );
}

/// The private chat with who has the username in `file`.
async fn chat_of(net: &dyn Network, id: &str, file: &str) -> Result<String> {
    let name = std::fs::read_to_string(file).context("nobody named")?;
    let name = name.trim().trim_start_matches('@');
    ensure!(!name.is_empty(), "nobody named");
    let people = net.people().context("no people here")?;
    let found = people.find_people(id, name).await?;
    let person = found
        .iter()
        .find(|person| person.username.eq_ignore_ascii_case(name))
        .context("nobody has that username")?;
    Ok(people.person_chat(id, &person.user).await?.id)
}

/// Which of the texts sent from here the other side has read.
async fn say_read(net: &dyn Network, id: &str, row: &ChatPreview, sent: &[String]) {
    let Ok(page) = net.messages(id, &row.id, None).await else {
        return;
    };
    for (n, text) in sent.iter().enumerate() {
        let own = page
            .iter()
            .rev()
            .find(|one| one.outgoing && one.text == *text);
        let Some(own) = own else {
            println!("{} text {}: not in the chat yet", now(), n + 1);
            continue;
        };
        let read = ReadMark::parse(&row.read_outbox).covers(&own.id, i64::from(own.date));
        println!(
            "{} text {}: sent {}, {}, {}",
            now(),
            n + 1,
            clock(i64::from(own.date)),
            own.sending
                .as_ref()
                .map_or("gone out".into(), |s| format!("{s:?}")),
            if read { "READ" } else { "not read" }
        );
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [network, account, chat, file] = args.as_slice() else {
        return Err(anyhow!("NETWORK ACCOUNT CHAT_ID FILE"));
    };
    let entry = registry()
        .into_iter()
        .find(|entry| entry.name == network)
        .ok_or_else(|| anyhow!("no network {network}"))?;
    let net = (entry.open)(default_root().join(network).join(account)).await?;
    let accounts = net.restore().await?;
    let id = accounts
        .first()
        .map(|account| account.id.clone())
        .ok_or_else(|| anyhow!("no account in {network}/{account}"))?;
    world::ready(net.as_ref(), &id, world::CONNECT).await;
    println!("{} connection {:?}", now(), net.connection(&id).await?);
    let found = match chat.strip_prefix("to:") {
        Some(file) => chat_of(net.as_ref(), &id, file).await,
        None => Ok(chat.clone()),
    };
    let chat = &match found {
        Ok(chat) => chat,
        Err(error) => {
            net.close().await;
            return Err(error);
        }
    };
    println!("{} the chat is there", now());
    let texts: Arc<Mutex<Vec<String>>> = Arc::default();
    let rows = net.chat_previews(&id).await?;
    if let Some(row) = rows.iter().find(|row| row.id == *chat) {
        say_row(row);
    }
    let listening = tokio::spawn({
        let (net, id, chat) = (net.clone(), id.clone(), chat.clone());
        let texts = texts.clone();
        async move {
            let mut first = true;
            loop {
                let Ok(events) = net.updates(&id, first).await else {
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    continue;
                };
                first = false;
                for event in events {
                    match event {
                        LiveEvent::Connection { state } => {
                            println!("{} connection {state:?}", now());
                        }
                        LiveEvent::Message { chat_id, message } if chat_id == chat => println!(
                            "{} {} of {}: {:?}",
                            now(),
                            if message.outgoing { "own" } else { "RECEIVED" },
                            clock(i64::from(message.date)),
                            message.text
                        ),
                        LiveEvent::Preview { preview } if preview.id == chat => {
                            say_row(&preview);
                            let sent = texts.lock().unwrap_or_else(|e| e.into_inner()).clone();
                            say_read(net.as_ref(), &id, &preview, &sent).await;
                        }
                        LiveEvent::Status { chat_id, status } if chat_id == chat => {
                            println!("{} online status {status:?}", now());
                        }
                        _ => {}
                    }
                }
            }
        }
    });
    let mut done = 0;
    'open: loop {
        tokio::time::sleep(Duration::from_millis(300)).await;
        let asked = std::fs::read_to_string(file).unwrap_or_default();
        // Whole lines only.
        let whole = asked.rfind('\n').map_or("", |end| &asked[..end]);
        for line in whole.lines().skip(done) {
            done += 1;
            if line == "/stop" {
                break 'open;
            }
            let sent = net
                .send_message(&id, chat, line, None, &SendOptions::default())
                .await;
            match sent {
                Ok(_) => {
                    println!("{} sent {line:?}", now());
                    let mut texts = texts.lock().unwrap_or_else(|e| e.into_inner());
                    texts.push(line.to_owned());
                }
                Err(error) => println!("{} NOT sent: {error}", now()),
            }
        }
    }
    listening.abort();
    net.close().await;
    println!("{} closed", now());
    Ok(())
}
