//! Checks reading the chat of the two test accounts as the app does it:
//! `page::Accounts`, what the app's `instagram_*` commands call, with the
//! message ids the page sends. Accounts `a` and `b` are already logged in
//! under `~/.local/share/crm-chat-dev/instagram/`.
//!
//! It writes only in the chat of the two, and of every other chat it says
//! nothing. It starts no login, and stops when Instagram rejects one. Run
//! it only when nothing else has the accounts open:
//!
//! ```text
//! cargo run -p crm-chat-instagram --example instagram_read_check -- [read | live | kept | gap ROOT CHAT]
//! ```
//!
//! `read` opens the chat at `a` as the page does and marks it read with the
//! ids the page sends (`markOpenRead`: every incoming line's id), then asks
//! a fresh chat list from Instagram, and `a`'s read mark, whether it is
//! read there too. `live` first has `b` send a message while `a` is open,
//! and checks that it reaches the open chat before reading it the same way.
//! `kept` is the phone after a restart: see `kept` below. `gap` is the
//! phone in the background: see `gap` below.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crm_chat_core::{Connection, LiveEvent, Message};
use crm_chat_instagram::page::Accounts;
use crm_chat_instagram::{api, Client, Session};

const WAIT: Duration = Duration::from_secs(40);

type Checked<T> = Result<T, String>;

fn check(what: &str, ok: bool) -> bool {
    println!("{} {what}", if ok { "ok  " } else { "FAIL" });
    ok
}

/// Waits until an account `restore` gave is connected.
async fn ready(accounts: &Accounts, id: &str) -> Checked<()> {
    let end = Instant::now() + WAIT;
    while Instant::now() < end {
        for event in accounts.updates(id, true).await? {
            match event {
                LiveEvent::Connection {
                    state: Connection::Ready,
                } => return Ok(()),
                LiveEvent::Connection {
                    state: Connection::LoggedOut,
                } => return Err(format!("{id} is logged out")),
                _ => {}
            }
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    Err(format!("{id} did not connect in {} s", WAIT.as_secs()))
}

/// `b`'s one chat: the chat of the two, by Instagram's thread id.
async fn the_chat(accounts: &Accounts) -> Checked<String> {
    let chats = accounts.chat_previews("b").await?;
    match &chats[..] {
        [chat] => Ok(chat
            .id
            .split_once(':')
            .ok_or("a chat id without its account")?
            .1
            .to_owned()),
        _ => Err(format!("b has {} chats, not one", chats.len())),
    }
}

/// The ids `markOpenRead` sends for the open chat's lines: the incoming
/// ones, at most the last 100.
fn page_ids(lines: &[Message]) -> Vec<String> {
    let ids: Vec<String> = lines
        .iter()
        .filter(|line| !line.outgoing)
        .map(|line| line.id.clone())
        .collect();
    ids[ids.len().saturating_sub(100)..].to_vec()
}

/// Whether Instagram, asked afresh, lists `chat` as unread at `a`; and
/// whether its newest incoming message is past `a`'s read mark.
async fn instagram_says(dir: &Path, chat: &str) -> Checked<(bool, bool)> {
    let client = Client::open(dir).map_err(|e| e.to_string())?;
    client.connect().await.map_err(|e| e.to_string())?;
    let page = client.chats(None, 20).await.map_err(|e| e.to_string())?;
    let row = page
        .chats
        .iter()
        .find(|row| row.id == chat)
        .ok_or("the chat is not on a's first page")?;
    let variables =
        serde_json::to_value(api::ThreadVariables::new(chat, 20)).map_err(|e| e.to_string())?;
    let data = client
        .graphql_raw(api::THREAD, &variables)
        .await
        .map_err(|e| e.to_string())?;
    let thread = &data["get_slide_thread_nullable"]["as_ig_direct_thread"];
    let me = thread["viewer"]["interop_messaging_user_fbid"]
        .as_str()
        .ok_or("the thread names no viewer")?;
    let millis = |value: &serde_json::Value| {
        value
            .as_str()
            .and_then(|text| text.parse::<i64>().ok())
            .unwrap_or_default()
    };
    let mark = thread["slide_read_receipts"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|receipt| receipt["participant_fbid"] == me)
        .map(|receipt| millis(&receipt["watermark_timestamp_ms"]))
        .unwrap_or_default();
    let newest = thread["slide_messages"]["edges"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|edge| &edge["node"])
        .find(|node| node["content_type"] != "REACTION_LOG_XMAT")
        .filter(|node| node["sender_fbid"] != me)
        .map(|node| millis(&node["timestamp_ms"]));
    Ok((row.unread, newest.is_some_and(|at| at > mark)))
}

/// Reads the chat at `a` as the page does, and says whether it stuck.
async fn read(accounts: &Accounts, root: &Path, chat: &str, lines: &[Message]) -> Checked<bool> {
    let ids = page_ids(lines);
    let newest = lines.iter().rev().find(|m| !m.outgoing);
    println!(
        "     marking read with {} ids, the newest incoming one at {}",
        ids.len(),
        newest.map(|m| m.date).unwrap_or_default()
    );
    let at_a = format!("a:{chat}");
    let marked = accounts.mark_read("a", &at_a, &ids).await;
    let mut ok = check(
        &format!(
            "mark_read answers {}",
            marked.as_ref().err().map_or("ok".to_owned(), |e| masked(e))
        ),
        marked.is_ok(),
    );
    let local = accounts
        .chat_previews("a")
        .await?
        .into_iter()
        .find(|row| row.id == at_a)
        .map(|row| row.unread);
    ok &= check(
        &format!("the app's own count says read ({local:?})"),
        local == Some(0),
    );
    let (unread, past) = instagram_says(&root.join("a"), chat).await?;
    ok &= check("a fresh chat list from Instagram says read", !unread);
    ok &= check("a's read mark reaches the newest incoming message", !past);
    Ok(ok)
}

/// An error without the ids it may carry.
fn masked(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_ascii_digit() { '#' } else { c })
        .collect()
}

/// What the page gets of `chat` at `a` until `until` says it has enough:
/// the messages not among `known`, and the list row's last unread count.
async fn gets(
    accounts: &Accounts,
    at_a: &str,
    known: &[Message],
    within: Duration,
    until: impl Fn(&[Message], Option<i32>) -> bool,
) -> Checked<(Vec<Message>, Option<i32>)> {
    let (mut lines, mut row) = (Vec::new(), None);
    let end = Instant::now() + within;
    while !until(&lines, row) && Instant::now() < end {
        for event in accounts.updates("a", false).await? {
            match event {
                LiveEvent::Message { chat_id, message }
                    if chat_id == at_a && known.iter().all(|line| line.id != message.id) =>
                {
                    lines.push(message);
                }
                LiveEvent::Preview { preview } if preview.id == at_a => {
                    row = Some(preview.unread);
                }
                _ => {}
            }
        }
    }
    Ok((lines, row))
}

async fn open(root: &Path, ids: &[&str]) -> Checked<Accounts> {
    for id in ids {
        Session::load(&root.join(id))
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("{id} has no saved login"))?;
    }
    let accounts = Accounts::new(root);
    accounts.restore().await?;
    for id in ids {
        ready(&accounts, id).await?;
    }
    Ok(accounts)
}

/// `read` and `live`.
async fn run(root: &Path, live: bool) -> Checked<bool> {
    let accounts = open(root, &["a", "b"]).await?;
    let chat = the_chat(&accounts).await?;
    let (at_a, at_b) = (format!("a:{chat}"), format!("b:{chat}"));
    // The page opens the chat: its newest messages.
    let mut lines = accounts.messages("a", &at_a, None).await?;
    println!("     a: {} messages on opening the chat", lines.len());
    let mut ok = true;
    if live {
        // Human pace.
        tokio::time::sleep(Duration::from_secs(5)).await;
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_secs();
        let sent = accounts
            .send_message("b", &at_b, &format!("read check {stamp}"), None)
            .await?;
        let (got, row) = gets(&accounts, &at_a, &lines, WAIT, |got, row| {
            row.is_some() && got.iter().any(|m| m.id == sent.id)
        })
        .await?;
        ok &= check(
            &format!("the list row turns unread ({row:?})"),
            row.is_some_and(|n| n > 0),
        );
        ok &= check(
            "the message reaches the open chat",
            got.iter().any(|m| m.id == sent.id),
        );
        lines.extend(got);
    }
    ok &= read(&accounts, root, &chat, &lines).await?;
    if live {
        // The page is back from the background: the live session starts
        // over with the same client, and still brings messages.
        accounts.network_changed("a").await?;
        let end = Instant::now() + WAIT;
        let mut states = Vec::new();
        while !states.contains(&Connection::Ready) && Instant::now() < end {
            for event in accounts.updates("a", false).await? {
                if let LiveEvent::Connection { state } = event {
                    states.push(state);
                }
            }
        }
        ok &= check(
            &format!("a changed network connects again ({states:?})"),
            states.ends_with(&[Connection::Ready]),
        );
        tokio::time::sleep(Duration::from_secs(5)).await;
        let sent = accounts
            .send_message("b", &at_b, "after the network changed", None)
            .await?;
        let (got, _) = gets(&accounts, &at_a, &lines, WAIT, |got, _| {
            got.iter().any(|m| m.id == sent.id)
        })
        .await?;
        ok &= check(
            "then a message reaches the open chat live",
            got.iter().any(|m| m.id == sent.id),
        );
        lines.extend(got);
        ok &= read(&accounts, root, &chat, &lines).await?;
    }
    accounts.close().await;
    Ok(ok)
}

/// `kept`: the phone's case. One run of the app opens the chat at `a`
/// (history) and gets `b`'s new message live, then ends with the chat
/// unread. The next run (the app restarted) has the page's kept lines and
/// opens the chat without loading it: it marks it read with the ids of
/// those lines, which this run has never seen.
async fn kept(root: &Path) -> Checked<bool> {
    let accounts = open(root, &["a", "b"]).await?;
    let chat = the_chat(&accounts).await?;
    let (at_a, at_b) = (format!("a:{chat}"), format!("b:{chat}"));
    let mut lines = accounts.messages("a", &at_a, None).await?;
    println!("     run 1: a has {} messages of the chat", lines.len());
    tokio::time::sleep(Duration::from_secs(5)).await;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_secs();
    let sent = accounts
        .send_message("b", &at_b, &format!("kept check {stamp}"), None)
        .await?;
    let (got, row) = gets(&accounts, &at_a, &lines, WAIT, |got, row| {
        row.is_some() && got.iter().any(|m| m.id == sent.id)
    })
    .await?;
    let mut ok = check(
        &format!("run 1: the row turns unread ({row:?}) and the message comes live"),
        row.is_some_and(|n| n > 0) && got.iter().any(|m| m.id == sent.id),
    );
    lines.extend(got);
    accounts.close().await;
    let (unread, _) = instagram_says(&root.join("a"), &chat).await?;
    ok &= check("between the runs Instagram says unread", unread);

    let accounts = open(root, &["a"]).await?;
    let local = accounts
        .chat_previews("a")
        .await?
        .into_iter()
        .find(|row| row.id == at_a)
        .map(|row| row.unread);
    ok &= check(
        &format!("run 2: the app's own count starts unread ({local:?})"),
        local.is_some_and(|n| n > 0),
    );
    ok &= read(&accounts, root, &chat, &lines).await?;
    accounts.close().await;
    Ok(ok)
}

/// `gap ROOT CHAT`: `a` alone (ROOT holds only `a`) opens the chat, then
/// waits while this process is frozen (`kill -STOP`, as Android freezes an
/// app in the background) and `b` sends to the chat from elsewhere. Once
/// thawed, the page must get the message in the open chat, not only an
/// unread row, and reading the chat must stick.
async fn gap(root: &Path, chat: &str) -> Checked<bool> {
    let accounts = open(root, &["a"]).await?;
    let at_a = format!("a:{chat}");
    let lines = accounts.messages("a", &at_a, None).await?;
    println!("     a: {} messages on opening the chat", lines.len());
    println!("     ready: freeze this process, send from b, let it go");
    use std::io::Write;
    std::io::stdout().flush().map_err(|e| e.to_string())?;
    // Until the row turns unread; then a while longer for the messages.
    let (mut got, mut row) = gets(
        &accounts,
        &at_a,
        &lines,
        Duration::from_secs(600),
        |_, row| row.is_some_and(|n| n > 0),
    )
    .await?;
    let (more, later) = gets(&accounts, &at_a, &lines, WAIT, |more, _| !more.is_empty()).await?;
    got.extend(more);
    row = later.or(row);
    let mut ok = check(
        &format!("the list row turned unread ({row:?})"),
        row.is_some_and(|n| n > 0) || later.is_some(),
    );
    ok &= check(
        &format!(
            "what came meanwhile reaches the open chat ({} messages)",
            got.len()
        ),
        !got.is_empty(),
    );
    let mut shown = lines;
    shown.extend(got);
    ok &= read(&accounts, root, chat, &shown).await?;
    accounts.close().await;
    Ok(ok)
}

#[tokio::main]
async fn main() -> std::process::ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "crm_chat_instagram=info".into()),
        )
        .with_writer(std::io::stderr)
        .init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let root = home.join(".local/share/crm-chat-dev/instagram");
    let result = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] | ["read"] => run(&root, false).await,
        ["live"] => run(&root, true).await,
        ["kept"] => kept(&root).await,
        ["gap", root, chat] => gap(Path::new(root), chat).await,
        _ => {
            eprintln!("usage: instagram_read_check [read | live | kept | gap ROOT CHAT]");
            return std::process::ExitCode::from(2);
        }
    };
    match result {
        Ok(true) => std::process::ExitCode::SUCCESS,
        Ok(false) => std::process::ExitCode::FAILURE,
        Err(error) => {
            eprintln!("error: {}", masked(&error));
            std::process::ExitCode::FAILURE
        }
    }
}
