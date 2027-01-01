//! Checks `page::Accounts`, what the app's `messenger_*` commands call,
//! between two accounts already logged in: `a` and `b` under
//! `~/.local/share/crm-chat-dev/messenger/`.
//!
//! It writes only in the encrypted dialog of the two, delivery receipts go
//! to the two only, and of every other chat it says no more than how many
//! there are. It starts no login. Run it only when nothing else has the
//! accounts open:
//!
//! ```text
//! cargo run -p crm-chat-messenger --example messenger_page_check [list]
//! ```
//!
//! `list` sends nothing: it opens the accounts and checks the chat list.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use base64::Engine;
use crm_chat_core::{Connection, LiveEvent, MediaKind, Message, Upload};
use crm_chat_messenger::page::Accounts;
use crm_chat_messenger::{ReceiptPolicy, Session};

const PHOTO: &[u8] = include_bytes!("../../../desktop/icons/128x128.png");
const WAIT: Duration = Duration::from_secs(40);

type Checked<T> = Result<T, String>;

/// An error without the ids it may carry.
fn masked(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_ascii_digit() { '#' } else { c })
        .collect()
}

async fn pace() {
    tokio::time::sleep(Duration::from_secs(4)).await;
}

/// Waits for an event of `chat` that `wanted` accepts.
async fn wait<T>(
    accounts: &Accounts,
    id: &str,
    chat: &str,
    wanted: impl Fn(&LiveEvent) -> Option<T>,
) -> Checked<T> {
    let end = Instant::now() + WAIT;
    while Instant::now() < end {
        for event in accounts.updates(id, false).await? {
            let here = match &event {
                LiveEvent::Message { chat_id, .. }
                | LiveEvent::Sent { chat_id, .. }
                | LiveEvent::Reactions { chat_id, .. } => chat_id == chat,
                LiveEvent::Preview { preview } => preview.id == chat,
                _ => false,
            };
            if here {
                if let Some(found) = wanted(&event) {
                    return Ok(found);
                }
            }
        }
    }
    Err(format!("{id}: nothing came in {} s", WAIT.as_secs()))
}

async fn received(accounts: &Accounts, id: &str, chat: &str, message: &str) -> Checked<Message> {
    wait(accounts, id, chat, |event| match event {
        LiveEvent::Message { message: got, .. } if got.id == message => Some(got.clone()),
        _ => None,
    })
    .await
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

fn check(what: &str, ok: bool) -> Checked<()> {
    println!("{} {what}", if ok { "ok  " } else { "FAIL" });
    if ok {
        Ok(())
    } else {
        Err(format!("failed: {what}"))
    }
}

fn upload(kind: MediaKind, name: &str, bytes: &[u8], caption: &str) -> Checked<Upload> {
    let mut upload: Upload = serde_json::from_value(serde_json::json!({
        "kind": "document",
        "name": name,
        "data": base64::engine::general_purpose::STANDARD.encode(bytes),
        "caption": caption,
    }))
    .map_err(|e| e.to_string())?;
    upload.kind = kind;
    if kind == MediaKind::Photo {
        upload.width = 128;
        upload.height = 128;
    }
    Ok(upload)
}

async fn same_file(accounts: &Accounts, id: &str, message: &Message, sent: &[u8]) -> Checked<bool> {
    let media = message.media.as_ref().ok_or("the message has no media")?;
    let data = accounts.file(id, media.file_id).await?;
    Ok(data == base64::engine::general_purpose::STANDARD.encode(sent))
}

async fn run(root: &Path, list: bool) -> Checked<()> {
    let user = |id: &str| -> Checked<String> {
        Ok(Session::load(&root.join(id))
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("{id} has no saved login"))?
            .user_id)
    };
    let (a, b) = (user("a")?, user("b")?);
    let receipts = ReceiptPolicy::Only(HashSet::from([a.clone(), b.clone()]));
    let at_a = format!("a:e:{b}");
    let at_b = format!("b:e:{a}");
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_secs();

    let accounts = Accounts::new(root, receipts.clone());
    let open = accounts.restore().await?;
    check("restore opens both accounts", open.len() == 2)?;
    for (id, dialog) in [("a", &at_a), ("b", &at_b)] {
        ready(&accounts, id).await?;
        let chats = accounts.chat_previews(id).await?;
        // A chat nobody could name is titled by its id.
        let named = chats
            .iter()
            .filter(|chat| chat.title.chars().any(char::is_alphabetic))
            .count();
        println!(
            "     {id}: {} chats in the list, {named} named",
            chats.len()
        );
        if let Some(chat) = chats.iter().find(|chat| chat.id == *dialog) {
            let named = chat.title.chars().any(char::is_alphabetic);
            println!("     {id}: the dialog is listed, named: {named}");
        }
        let first = accounts.updates(id, true).await?;
        check(
            "the first poll says the connection",
            matches!(first.first(), Some(LiveEvent::Connection { .. })),
        )?;
    }

    if list {
        accounts.close().await;
        return Ok(());
    }

    pace().await;
    let text = format!("page check {stamp}");
    let hello = accounts.send_message("b", &at_b, &text, None).await?;
    let got = received(&accounts, "a", &at_a, &hello.id).await?;
    check(
        "text b -> a arrives live",
        got.text == text && !got.outgoing,
    )?;
    let named = got.sender.as_ref().is_some_and(|s| !s.name.is_empty());
    println!("     the sender has a name: {named}");

    pace().await;
    let answer = accounts
        .send_message("a", &at_a, "a reply", Some(&hello.id))
        .await?;
    let got = received(&accounts, "b", &at_b, &answer.id).await?;
    check(
        "reply a -> b quotes the message",
        got.reply
            .as_ref()
            .is_some_and(|r| r.message_id == hello.id && r.text == text),
    )?;

    pace().await;
    accounts.react("b", &at_b, &answer.id, "👍", true).await?;
    let on = wait(&accounts, "a", &at_a, |event| match event {
        LiveEvent::Reactions {
            message_id,
            reactions,
            ..
        } if *message_id == answer.id => Some(reactions.clone()),
        _ => None,
    })
    .await?;
    check(
        "reaction b -> a",
        on.len() == 1 && on[0].emoji == "👍" && on[0].count == 1 && !on[0].chosen,
    )?;
    pace().await;
    accounts.react("b", &at_b, &answer.id, "👍", false).await?;
    let off = wait(&accounts, "a", &at_a, |event| match event {
        LiveEvent::Reactions {
            message_id,
            reactions,
            ..
        } if *message_id == answer.id => Some(reactions.len()),
        _ => None,
    })
    .await?;
    check("the reaction is taken back", off == 0)?;

    pace().await;
    let photo = upload(MediaKind::Photo, "check.png", PHOTO, "")?;
    let photo = accounts.send_media("a", &at_a, photo).await?;
    let got = received(&accounts, "b", &at_b, &photo.id).await?;
    check(
        "photo a -> b downloads whole",
        same_file(&accounts, "b", &got, PHOTO).await?,
    )?;
    pace().await;
    let note = format!("a file, {stamp}\n").into_bytes();
    let file = upload(MediaKind::Document, "check.txt", &note, "its caption")?;
    let file = accounts.send_media("b", &at_b, file).await?;
    let (mut caption, mut sent) = (None, None);
    let end = Instant::now() + WAIT;
    while (caption.is_none() || sent.is_none()) && Instant::now() < end {
        for event in accounts.updates("a", false).await? {
            let LiveEvent::Message { chat_id, message } = event else {
                continue;
            };
            if chat_id != at_a {
                continue;
            }
            if message.id == file.id {
                sent = Some(message);
            } else if message.text == "its caption" {
                caption = Some(message);
            }
        }
    }
    let sent = sent.ok_or("no file")?;
    check(
        "file b -> a downloads whole, its caption after it",
        same_file(&accounts, "a", &sent, &note).await?,
    )?;

    pace().await;
    let last = caption.ok_or("no caption")?;
    accounts
        .mark_read("a", &at_a, std::slice::from_ref(&last.id))
        .await?;
    let read = wait(&accounts, "b", &at_b, |event| match event {
        LiveEvent::Preview { preview } => {
            match crm_chat_core::ReadMark::parse(&preview.read_outbox) {
                crm_chat_core::ReadMark::Until(r) if r > 0 => Some(r),
                _ => None,
            }
        }
        _ => None,
    })
    .await?;
    check("read receipt a -> b", read >= i64::from(hello.date))?;

    let ids = |list: &[Message]| list.iter().map(|m| m.id.clone()).collect::<Vec<_>>();
    let page = accounts.messages("a", &at_a, None).await?;
    let known = ids(&page);
    check(
        "history has them all, oldest first",
        [&hello.id, &answer.id, &photo.id, &file.id, &last.id]
            .iter()
            .all(|id| known.contains(id))
            && page.is_sorted_by_key(|m| m.date),
    )?;
    let older = accounts.messages("a", &at_a, Some(&answer.id)).await?;
    check(
        "an older page ends before its message",
        older.last().is_some_and(|m| m.id == hello.id),
    )?;
    // The dialog's part from before it was encrypted, if Messenger has one.
    match accounts.messages("a", &format!("a:m:{b}"), None).await {
        Ok(list) => println!(
            "     mailbox history of the dialog: {} messages",
            list.len()
        ),
        Err(error) => println!("     mailbox history of the dialog: {}", masked(&error)),
    }
    accounts.close().await;

    tokio::time::sleep(Duration::from_secs(10)).await;
    let accounts = Accounts::new(root, receipts);
    check(
        "both accounts open again",
        accounts.restore().await?.len() == 2,
    )?;
    ready(&accounts, "a").await?;
    ready(&accounts, "b").await?;
    let again = accounts.messages("a", &at_a, None).await?;
    check(
        "history outlives a restart",
        known.iter().all(|id| ids(&again).contains(id)),
    )?;
    check(
        "the dialog is in the chat list",
        accounts
            .chat_previews("a")
            .await?
            .iter()
            .any(|chat| chat.id == at_a),
    )?;
    let got = again.iter().find(|m| m.id == file.id).ok_or("no file")?;
    check(
        "a file from before the restart still opens",
        same_file(&accounts, "a", got, &note).await?,
    )?;
    accounts.close().await;
    Ok(())
}

#[tokio::main]
async fn main() {
    let root = std::env::var_os("HOME")
        .map(|home| PathBuf::from(home).join(".local/share/crm-chat-dev/messenger"))
        .expect("HOME is set");
    if let Err(error) = run(&root, std::env::args().nth(1).as_deref() == Some("list")).await {
        eprintln!("stopped: {}", masked(&error));
        std::process::exit(1);
    }
    println!("all done");
}
