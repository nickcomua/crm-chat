//! Checks `page::Accounts`, what the app's `instagram_*` commands call,
//! between two accounts already logged in: `a` and `b` under
//! `~/.local/share/crm-chat-dev/instagram/`.
//!
//! It writes only in the chat of the two, and of every other chat it says
//! no more than how many there are. It starts no login, and stops when
//! Instagram rejects one. Run it only when nothing else has the accounts
//! open:
//!
//! ```text
//! cargo run -p crm-chat-instagram --example instagram_page_check -- [list | VOICE.ogg]
//! ```
//!
//! `list` sends nothing: it opens the accounts and finds the chat. A voice
//! file is sent as a voice message too.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use base64::Engine;
use crm_chat_core::{ChatKind, Connection, LiveEvent, MediaKind, Message, Upload};
use crm_chat_instagram::page::Accounts;
use crm_chat_instagram::Session;

const PHOTO: &[u8] = include_bytes!("../../../desktop/icons/128x128.png");
const WAIT: Duration = Duration::from_secs(40);

type Checked<T> = Result<T, String>;

/// An error without the ids it may carry.
fn masked(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_ascii_digit() { '#' } else { c })
        .collect()
}

/// Between two sends, as a person types.
async fn pace() {
    tokio::time::sleep(Duration::from_secs(5)).await;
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
    // What a command answers says why.
    let why = accounts.messages(id, &format!("{id}:1"), None).await;
    Err(format!(
        "{id} did not connect in {} s: {}",
        WAIT.as_secs(),
        why.err().unwrap_or_default()
    ))
}

fn check(what: &str, ok: bool) -> Checked<()> {
    println!("{} {what}", if ok { "ok  " } else { "FAIL" });
    if ok {
        Ok(())
    } else {
        Err(format!("failed: {what}"))
    }
}

fn encode(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

fn upload(kind: MediaKind, name: &str, bytes: &[u8], caption: &str) -> Checked<Upload> {
    let mut upload: Upload = serde_json::from_value(serde_json::json!({
        "kind": "document",
        "name": name,
        "data": encode(bytes),
        "caption": caption,
    }))
    .map_err(|e| e.to_string())?;
    upload.kind = kind;
    Ok(upload)
}

async fn downloaded(accounts: &Accounts, id: &str, message: &Message) -> Checked<String> {
    let media = message.media.as_ref().ok_or("the message has no media")?;
    accounts.file(id, media.file_id).await
}

/// The username Instagram knows an account by: the chat of the two is found
/// by it.
async fn username(root: &Path, id: &str) -> Checked<String> {
    let overview = std::fs::read(root.join(id).join("overview.json")).map_err(|e| e.to_string())?;
    let overview: serde_json::Value =
        serde_json::from_slice(&overview).map_err(|e| e.to_string())?;
    overview["username"]
        .as_str()
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| format!("{id} has no username"))
}

/// The dialog of `id` whose one other member is `other`, by its place in
/// the saved chat list.
fn dialog(root: &Path, id: &str, other: &str) -> Checked<String> {
    let overview = std::fs::read(root.join(id).join("overview.json")).map_err(|e| e.to_string())?;
    let overview: serde_json::Value =
        serde_json::from_slice(&overview).map_err(|e| e.to_string())?;
    let chats = overview["chats"].as_array().ok_or("no chats")?;
    let found: Vec<&str> = chats
        .iter()
        .filter(|chat| {
            chat["kind"] == "Dialog"
                && chat["members"]
                    .as_array()
                    .is_some_and(|members| members.len() == 1 && members[0]["username"] == other)
        })
        .filter_map(|chat| chat["id"].as_str())
        .collect();
    match found[..] {
        [chat] => Ok(format!("{id}:{chat}")),
        _ => Err(format!("{id}: {} dialogs with the other", found.len())),
    }
}

async fn run(root: &Path, list: bool, voice: Option<Vec<u8>>) -> Checked<()> {
    for id in ["a", "b"] {
        Session::load(&root.join(id))
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("{id} has no saved login"))?;
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_secs();

    let accounts = Accounts::new(root);
    let open = accounts.restore().await?;
    check("restore opens both accounts", open.len() == 2)?;
    for id in ["a", "b"] {
        ready(&accounts, id).await?;
        let chats = accounts.chat_previews(id).await?;
        let named = chats.iter().filter(|chat| !chat.title.is_empty()).count();
        println!(
            "     {id}: {} chats in the list, {named} named",
            chats.len()
        );
        let first = accounts.updates(id, true).await?;
        check(
            "the first poll says the connection",
            matches!(first.first(), Some(LiveEvent::Connection { .. })),
        )?;
    }
    let at_a = dialog(root, "a", &username(root, "b").await?)?;
    let at_b = dialog(root, "b", &username(root, "a").await?)?;
    for (id, chat) in [("a", &at_a), ("b", &at_b)] {
        let listed = accounts.chat_previews(id).await?;
        check(
            "the chat of the two is listed",
            listed
                .iter()
                .any(|row| row.id == *chat && row.kind == ChatKind::Dialog),
        )?;
        let history = accounts.messages(id, chat, None).await?;
        println!(
            "     {id}: {} messages of it on the first page",
            history.len()
        );
        check(
            "its history is oldest first",
            history.is_sorted_by_key(|m| m.date),
        )?;
        if let Some(oldest) = history.first() {
            let older = accounts.messages(id, chat, Some(&oldest.id)).await?;
            check(
                "an older page ends before it",
                older.last().is_none_or(|m| m.date <= oldest.date)
                    && older.iter().all(|m| history.iter().all(|h| h.id != m.id)),
            )?;
            println!("     {id}: {} older messages", older.len());
        }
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
    check(
        "the sender has a name",
        got.sender.as_ref().is_some_and(|s| !s.name.is_empty()),
    )?;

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

    for (add, count) in [(true, 1), (false, 0)] {
        pace().await;
        accounts.react("b", &at_b, &answer.id, "👍", add).await?;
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
            if add {
                "reaction b -> a"
            } else {
                "the reaction is taken back"
            },
            on.len() == count
                && on
                    .iter()
                    .all(|r| r.emoji == "👍" && r.count == 1 && !r.chosen),
        )?;
    }

    pace().await;
    let photo = upload(MediaKind::Photo, "check.png", PHOTO, "")?;
    let photo = accounts.send_media("a", &at_a, photo).await?;
    let got = received(&accounts, "b", &at_b, &photo.id).await?;
    let here = downloaded(&accounts, "b", &got).await?;
    println!(
        "     the photo came {}",
        if here == encode(PHOTO) {
            "byte for byte"
        } else {
            "encoded again by Instagram"
        }
    );
    check("photo a -> b downloads", here.len() > 100)?;

    // In pieces, as the page streams a file.
    pace().await;
    let note = format!("a file, {stamp}\n").into_bytes();
    let (head, tail) = note.split_at(5);
    let part = accounts.upload_part("b", None, 0, &encode(head)).await?;
    accounts
        .upload_part("b", Some(&part), 5, &encode(tail))
        .await?;
    let mut file = upload(MediaKind::Document, "check.txt", &[], "its caption")?;
    file.part = Some(part);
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
        downloaded(&accounts, "a", &sent).await? == encode(&note),
    )?;
    let mut last = caption.ok_or("no caption")?;

    if let Some(bytes) = voice {
        pace().await;
        let voice = upload(MediaKind::Voice, "voice.ogg", &bytes, "")?;
        let voice = accounts.send_media("b", &at_b, voice).await?;
        let got = received(&accounts, "a", &at_a, &voice.id).await?;
        let media = got.media.as_ref().ok_or("the voice has no media")?;
        println!(
            "     the voice came as {:?}, {}, {} s, {} waveform samples",
            media.kind,
            media.mime,
            media.duration,
            media.waveform.len()
        );
        check(
            "voice b -> a is a voice message and downloads",
            media.kind == MediaKind::Voice && downloaded(&accounts, "a", &got).await?.len() > 100,
        )?;
        last = got;
    }

    pace().await;
    accounts
        .mark_read("a", &at_a, std::slice::from_ref(&last.id))
        .await?;
    let read = wait(&accounts, "b", &at_b, |event| match event {
        LiveEvent::Preview { preview } => {
            crm_chat_core::ReadMark::parse(&preview.read_outbox)
                .covers(&last.id, i64::from(last.date))
                .then_some(())
        }
        _ => None,
    })
    .await;
    check("read receipt a -> b", read.is_ok())?;
    check(
        "the chat is read at a",
        accounts
            .chat_previews("a")
            .await?
            .iter()
            .any(|row| row.id == at_a && row.unread == 0),
    )?;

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
    accounts.close().await;

    tokio::time::sleep(Duration::from_secs(10)).await;
    let accounts = Accounts::new(root);
    check(
        "both accounts open again",
        accounts.restore().await?.len() == 2,
    )?;
    // Before Instagram is reached: from what this device keeps.
    check(
        "the chat list shows at once",
        accounts
            .chat_previews("a")
            .await?
            .iter()
            .any(|row| row.id == at_a),
    )?;
    ready(&accounts, "a").await?;
    ready(&accounts, "b").await?;
    // This launch met fewer files: their ids differ from before.
    let again = accounts.messages("a", &at_a, None).await?;
    let got = again.iter().find(|m| m.id == file.id).ok_or("no file")?;
    check(
        "a file from before the restart still opens as itself",
        downloaded(&accounts, "a", got).await? == encode(&note),
    )?;
    accounts.close().await;
    Ok(())
}

#[tokio::main]
async fn main() {
    let root = std::env::var_os("HOME")
        .map(|home| PathBuf::from(home).join(".local/share/crm-chat-dev/instagram"))
        .expect("HOME is set");
    let argument = std::env::args().nth(1);
    let list = argument.as_deref() == Some("list");
    let voice = argument
        .filter(|_| !list)
        .map(|path| std::fs::read(path).expect("the voice file"));
    if let Err(error) = run(&root, list, voice).await {
        eprintln!("stopped: {}", masked(&error));
        std::process::exit(1);
    }
    println!("all done");
}
