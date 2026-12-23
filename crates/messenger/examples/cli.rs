//! Drives a Messenger account from a terminal.
//!
//! ```text
//! cargo run -p crm-chat-messenger --example cli -- [--account NAME] COMMAND
//! ```
//!
//! The account lives in `~/.local/share/crm-chat-dev/messenger/NAME/`
//! (`--dir` overrides it). Commands:
//!
//! - `login [--browser PATH]`: opens a Chromium window with its own profile
//!   on facebook.com; log in there, then close the window.
//! - `login --cookies FILE [--user-agent UA]`: takes a browser's cookies
//!   instead (formats: see `CookieJar::import`).
//! - `whoami`: shows the saved login.
//! - `chats`: connects and prints the chat list.
//! - `history CHAT [--before TS:ID] [--wait SECS]`: a page of a chat's history;
//!   `--wait` first lets what came while away arrive. Sends no receipts.
//! - `backup status|code|pin|finish`: the encrypted backup of old messages:
//!   whether there is one and how many PIN attempts are left; or opens it
//!   with the recovery code or the PIN, read from stdin, which **adds a
//!   device to the account's backup**; or finishes a restore that was cut
//!   off. Refuses, without connecting, while `backup::LIVE` is `false`.
//!   `history` shows older messages after it.
//! - `raw NAME VARIABLES OUT`: a read-only facebook.com query (see
//!   `people::READ_ONLY`), every line of its answer, to the file `OUT`.
//! - `people search TEXT|card USER|asking`: what facebook.com says of
//!   people (ids and states only); `people add|cancel|confirm|delete USER`
//!   presses that friend button.
//! - `run --peer ID`: connects and prints events; reads commands from
//!   stdin, one per line, for the encrypted dialog with `ID` only:
//!   `send TEXT`, `reply MSG TEXT`, `react MSG EMOJI`, `unreact MSG`,
//!   `photo PATH`, `file PATH`, `voice PATH`, `video PATH`,
//!   `download MSG DIR`, `read MSG`, `history`, `chats`, `mute`, `unmute`,
//!   `archive`, `unarchive`, `unread`, `markread`, `typing`, `stoptyping`,
//!   `edit MSG TEXT`, `unsend MSG`, `requests`,
//!   `deletechat` (for this account only), `quit`.
//!   Delivery receipts go to `ID` only.

#[path = "cli/browser.rs"]
mod browser;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use crm_chat_messenger::backup::{BackupError, Method, Secret, LIVE};
use crm_chat_messenger::{
    BrowserIdentity, ChatId, Client, ClientOptions, CookieJar, Event, HistoryCursor, MediaKind,
    Message, ReceiptPolicy, Session, Upload,
};
use tokio::io::AsyncBufReadExt;

struct Args {
    dir: PathBuf,
    command: Vec<String>,
}

fn data_home() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))
        .expect("HOME is set")
}

fn parse_args() -> Args {
    let mut account = "a".to_owned();
    let mut dir = None;
    let mut command = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--account" => account = args.next().expect("--account NAME"),
            "--dir" => dir = Some(PathBuf::from(args.next().expect("--dir PATH"))),
            _ => command.push(arg),
        }
    }
    let dir = dir.unwrap_or_else(|| data_home().join("crm-chat-dev/messenger").join(&account));
    Args { dir, command }
}

fn option(command: &[String], name: &str) -> Option<String> {
    command
        .iter()
        .position(|a| a == name)
        .and_then(|i| command.get(i + 1).cloned())
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "crm_chat_messenger=info".into()),
        )
        .with_writer(std::io::stderr)
        .init();
    let args = parse_args();
    let result = match args.command.first().map(String::as_str) {
        Some("login") => login(&args).await,
        Some("whoami") => whoami(&args).await,
        Some("chats") => chats(&args).await,
        Some("raw") => raw(&args).await,
        Some("people") => people(&args).await,
        Some("history") => history(&args).await,
        Some("backup") => backup(&args).await,
        Some("run") => run(&args).await,
        _ => Err("usage: cli [--account NAME] login|whoami|chats|history|backup|run …".to_owned()),
    };
    if let Err(error) = result {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

async fn login(args: &Args) -> Result<(), String> {
    let session = if let Some(file) = option(&args.command, "--cookies") {
        let text = std::fs::read_to_string(&file).map_err(|e| format!("{file}: {e}"))?;
        let cookies = CookieJar::import(&text, ".facebook.com").map_err(|e| e.to_string())?;
        // Cookies replayed as another browser than the one they came from
        // are what Facebook's checks look for (the second session of A
        // was logged out so): the browser's User-Agent is required, and
        // its hints are made as that Chrome makes them.
        let agent = option(&args.command, "--user-agent").ok_or(
            "--cookies needs --user-agent: the User-Agent of the browser the cookies came from",
        )?;
        let identity = BrowserIdentity::from_user_agent(&agent);
        Session::from_cookies(cookies, identity).map_err(|e| e.to_string())?
    } else {
        let chromium = option(&args.command, "--browser").unwrap_or_else(|| "chromium".to_owned());
        let profile = browser::profile_dir(&args.dir);
        println!(
            "A Chromium window opens on facebook.com (profile {}).",
            profile.display()
        );
        println!("Log in there. Then close the window to finish.");
        let login = browser::login(
            &chromium,
            &profile,
            "https://www.facebook.com/login/",
            |user| println!("Logged in as Facebook user {user}. Close the window when done."),
        )
        .await?;
        println!("browser: {}", login.identity.user_agent);
        for (name, value) in &login.identity.client_hints {
            println!("browser: {name}: {value}");
        }
        Session::from_cookies(login.cookies, login.identity)
            .map_err(|e| format!("the window closed before a Facebook login ({e})"))?
    };
    session.save(&args.dir).map_err(|e| e.to_string())?;
    println!(
        "Saved the login of user {} in {}",
        session.user_id,
        Session::path(&args.dir).display()
    );
    Ok(())
}

async fn whoami(args: &Args) -> Result<(), String> {
    let session = Session::load(&args.dir)
        .map_err(|e| e.to_string())?
        .ok_or("no saved login: run `login` first")?;
    println!("user {}", session.user_id);
    println!("user agent {}", session.identity.user_agent);
    for (name, value) in &session.identity.client_hints {
        println!("{name}: {value}");
    }
    Ok(())
}

async fn open(
    args: &Args,
    receipts: ReceiptPolicy,
) -> Result<(Client, tokio::sync::mpsc::UnboundedReceiver<Event>), String> {
    let (client, events) = Client::open(&args.dir, ClientOptions { receipts })
        .await
        .map_err(|e| e.to_string())?;
    println!(
        "connected as {} ({}), encrypted-chat device {}",
        client.user_id(),
        client.name(),
        client.device()
    );
    Ok((client, events))
}

fn print_chats(client: &Client) {
    for chat in client.chats() {
        println!(
            "{} {:?} {:?} unread={}",
            chat.id, chat.kind, chat.title, chat.unread
        );
    }
}

/// `raw NAME VARIABLES OUT`: one of `crate::people`'s read-only queries,
/// its answer written to OUT (not shown: it names people).
async fn raw(args: &Args) -> Result<(), String> {
    let (Some(name), Some(variables), Some(out)) = (
        args.command.get(1),
        args.command.get(2),
        args.command.get(3),
    ) else {
        return Err("usage: raw NAME VARIABLES OUT".into());
    };
    let variables: serde_json::Value =
        serde_json::from_str(variables).map_err(|e| e.to_string())?;
    let (client, _events) = open(args, ReceiptPolicy::None).await?;
    let data = client.read_raw(name, &variables).await;
    client.close().map_err(|e| e.to_string())?;
    let data = data.map_err(|e| e.to_string())?;
    std::fs::write(out, serde_json::to_vec_pretty(&data).unwrap_or_default())
        .map_err(|e| e.to_string())?;
    println!("{name}: wrote {out}");
    Ok(())
}

/// `people search TEXT|card USER|asking|add USER|cancel USER|confirm USER|delete USER`.
/// Prints ids and states, never names.
async fn people(args: &Args) -> Result<(), String> {
    use crm_chat_messenger::people::{FbPerson, Relate};
    let verb = args.command.get(1).map(String::as_str);
    let what = args.command.get(2).cloned().unwrap_or_default();
    let show = |person: &FbPerson| {
        println!(
            "{} {:?} picture:{} link:{}",
            person.id,
            person.friendship,
            person.picture.is_some(),
            !person.url.is_empty()
        );
    };
    let (client, _events) = open(args, ReceiptPolicy::None).await?;
    let done = match verb {
        Some("search") => client.find_people(&what).await.map(|found| {
            println!("{} found", found.len());
            found.iter().for_each(show);
        }),
        Some("card") => client.person(&what).await.map(|person| show(&person)),
        Some("asking") => client.people_asking().await.map(|found| {
            println!("{} requests", found.len());
            found.iter().for_each(show);
        }),
        Some(button @ ("add" | "cancel" | "confirm" | "delete")) => {
            let how = match button {
                "add" => Relate::Add,
                "cancel" => Relate::Cancel,
                "confirm" => Relate::Confirm,
                _ => Relate::Delete,
            };
            client
                .relate(&what, how)
                .await
                .map(|()| println!("{button}: done"))
        }
        _ => {
            client.close().map_err(|e| e.to_string())?;
            return Err(
                "usage: people search TEXT|card USER|asking|add|cancel|confirm|delete USER".into(),
            );
        }
    };
    client.close().map_err(|e| e.to_string())?;
    done.map_err(|e| e.to_string())
}

async fn chats(args: &Args) -> Result<(), String> {
    let (client, _events) = open(args, ReceiptPolicy::None).await?;
    print_chats(&client);
    client.close().map_err(|e| e.to_string())
}

fn print_message(message: &Message) {
    let media: Vec<String> = message
        .media
        .iter()
        .map(|m| {
            format!(
                "{:?} {} {} bytes {}x{}",
                m.kind, m.mime, m.size, m.width, m.height
            )
        })
        .collect();
    println!(
        "  {} {} from {}{}: {:?}{}{}{}{}",
        message.timestamp_ms,
        message.id,
        message.sender_id,
        if message.outgoing { " (me)" } else { "" },
        message.text,
        if media.is_empty() {
            String::new()
        } else {
            format!(" media=[{}]", media.join("; "))
        },
        message
            .reply_to
            .as_ref()
            .map(|r| format!(" reply-to={}", r.message_id))
            .unwrap_or_default(),
        if message.reactions.is_empty() {
            String::new()
        } else {
            format!(" reactions={:?}", message.reactions)
        },
        match (message.deleted, message.edited) {
            (true, _) => " [unsent]",
            (false, true) => " [edited]",
            _ => "",
        }
    );
}

async fn history(args: &Args) -> Result<(), String> {
    let chat: ChatId = args
        .command
        .get(1)
        .ok_or("history CHAT")?
        .parse()
        .map_err(|e: crm_chat_messenger::Error| e.to_string())?;
    let before = option(&args.command, "--before").and_then(|b| {
        let (ts, id) = b.split_once(':')?;
        Some(HistoryCursor {
            timestamp_ms: ts.parse().ok()?,
            message_id: id.to_owned(),
        })
    });
    let (client, _events) = open(args, ReceiptPolicy::None).await?;
    // --wait: lets the messages that came while away arrive first.
    if let Some(wait) = option(&args.command, "--wait").and_then(|s| s.parse().ok()) {
        tokio::time::sleep(std::time::Duration::from_secs(wait)).await;
    }
    let page = client
        .history(&chat, before.as_ref(), 20)
        .await
        .map_err(|e| e.to_string())?;
    for message in &page.messages {
        print_message(message);
    }
    if let Some(before) = page.before {
        println!(
            "older: --before {}:{}",
            before.timestamp_ms, before.message_id
        );
    }
    client.close().map_err(|e| e.to_string())
}

/// One attempt, never repeated: run it again to try again.
async fn backup(args: &Args) -> Result<(), String> {
    if !LIVE {
        return Err(BackupError::Off.to_string());
    }
    // Read before connecting. The terminal shows what is typed.
    let secret = |what: &str| {
        eprintln!("Type the {what}, then Enter:");
        let mut line = String::new();
        std::io::stdin()
            .read_line(&mut line)
            .map_err(|error| error.to_string())?;
        Ok::<_, String>(Secret::from(line))
    };
    let method = match args.command.get(1).map(String::as_str) {
        Some("status") => None,
        Some("code") => Some(Method::Code(secret("recovery code")?)),
        Some("pin") => Some(Method::Pin(secret("PIN")?)),
        Some("finish") => Some(Method::Finish),
        _ => return Err("backup status|code|pin|finish".to_owned()),
    };
    let (client, _events) = open(args, ReceiptPolicy::None).await?;
    let done = match method {
        None => client.backup_check().await.map(|status| {
            let attempts = status
                .attempts
                .map_or("unknown".to_owned(), |n| n.to_string());
            println!(
                "backup found; PIN: {}; attempts left: {attempts}",
                status.pin
            );
            if let Some(refusal) = status.pin_refusal() {
                println!("{refusal}");
            }
        }),
        Some(method) => client.backup_restore(method).await.map(|()| {
            println!("restored: `history CHAT --before …` now shows older messages");
        }),
    };
    client.close().map_err(|e| e.to_string())?;
    done.map_err(|error| error.to_string())
}

fn guess_mime(path: &str) -> &'static str {
    match path
        .rsplit('.')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "mp4" => "video/mp4",
        "ogg" | "opus" => "audio/ogg; codecs=opus",
        "m4a" | "aac" => "audio/mp4",
        "txt" => "text/plain",
        "pdf" => "application/pdf",
        _ => "application/octet-stream",
    }
}

/// Reads a JPEG's or PNG's size from its header.
fn image_size(bytes: &[u8]) -> (u32, u32) {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) && bytes.len() > 24 {
        let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
        let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
        return (w, h);
    }
    let mut i = 2;
    while i + 9 < bytes.len() {
        if bytes[i] != 0xff {
            break;
        }
        let marker = bytes[i + 1];
        let len = usize::from(u16::from_be_bytes([bytes[i + 2], bytes[i + 3]]));
        if (0xc0..=0xc3).contains(&marker) {
            let h = u32::from(u16::from_be_bytes([bytes[i + 5], bytes[i + 6]]));
            let w = u32::from(u16::from_be_bytes([bytes[i + 7], bytes[i + 8]]));
            return (w, h);
        }
        i += 2 + len;
    }
    (0, 0)
}

async fn run(args: &Args) -> Result<(), String> {
    // --chat: a chat that is not end-to-end encrypted, as `chats` lists it.
    let key = option(&args.command, "--chat").and_then(|id| ChatId(id).thread_key());
    let peer = match key {
        Some(_) => String::new(),
        None => option(&args.command, "--peer").ok_or("run --peer FACEBOOK_ID or --chat m:KEY")?,
    };
    let chat = key.map_or_else(|| ChatId::encrypted_dialog(&peer), ChatId::mailbox);
    let (client, mut events) =
        open(args, ReceiptPolicy::Only(HashSet::from([peer.clone()]))).await?;
    println!("ready: commands go to {chat} only");
    let mut seen: HashMap<String, Message> = HashMap::new();
    let mut lines = tokio::io::BufReader::new(tokio::io::stdin()).lines();
    loop {
        tokio::select! {
            event = events.recv() => {
                let Some(event) = event else { break };
                if let Event::Message { message } = &event {
                    if message.chat_id == chat {
                        seen.insert(message.id.clone(), message.clone());
                        println!("event: message in {}", message.chat_id);
                        print_message(message);
                        continue;
                    }
                    // Other chats: say that something arrived, not what.
                    println!("event: a message in {}", message.chat_id);
                    continue;
                }
                println!("event: {}", serde_json::to_string(&event).unwrap_or_default());
            }
            line = lines.next_line() => {
                let Ok(Some(line)) = line else { break };
                let line = line.trim().to_owned();
                if line.is_empty() {
                    continue;
                }
                if line == "quit" {
                    break;
                }
                match command(&client, &chat, &line, &mut seen).await {
                    Ok(()) => println!("ok: {line}"),
                    Err(e) => println!("failed: {line}: {e}"),
                }
            }
        }
    }
    client.close().map_err(|e| e.to_string())
}

async fn command(
    client: &Client,
    chat: &ChatId,
    line: &str,
    seen: &mut HashMap<String, Message>,
) -> Result<(), String> {
    let (verb, rest) = line.split_once(' ').unwrap_or((line, ""));
    let err = |e: crm_chat_messenger::Error| e.to_string();
    match verb {
        "send" => {
            let m = client.send_text(chat, rest, None).await.map_err(err)?;
            print_message(&m);
            seen.insert(m.id.clone(), m);
        }
        "reply" => {
            let (target, text) = rest.split_once(' ').ok_or("reply MSG TEXT")?;
            let m = client
                .send_text(chat, text, Some(target))
                .await
                .map_err(err)?;
            print_message(&m);
            seen.insert(m.id.clone(), m);
        }
        "react" => {
            let (target, emoji) = rest.split_once(' ').ok_or("react MSG EMOJI")?;
            client.react(chat, target, Some(emoji)).await.map_err(err)?;
        }
        "unreact" => client.react(chat, rest, None).await.map_err(err)?,
        "photo" | "file" | "voice" | "video" => {
            let bytes = std::fs::read(rest).map_err(|e| format!("{rest}: {e}"))?;
            let kind = match verb {
                "photo" => MediaKind::Photo,
                "voice" => MediaKind::Voice,
                "video" => MediaKind::Video,
                _ => MediaKind::Document,
            };
            let (width, height) = if kind == MediaKind::Photo {
                image_size(&bytes)
            } else {
                (0, 0)
            };
            let name = std::path::Path::new(rest)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("file");
            let m = client
                .send_media(
                    chat,
                    Upload {
                        kind,
                        bytes: &bytes,
                        name,
                        mime: guess_mime(rest),
                        width,
                        height,
                        seconds: if kind == MediaKind::Voice { 3 } else { 0 },
                        caption: "",
                    },
                    None,
                    std::sync::Arc::new(|_, _| {}),
                )
                .await
                .map_err(err)?;
            print_message(&m);
            seen.insert(m.id.clone(), m);
        }
        "download" => {
            let (id, dir) = rest.split_once(' ').ok_or("download MSG DIR")?;
            let message = seen.get(id).ok_or("no such message in this dialog")?;
            for (i, media) in message.media.iter().enumerate() {
                let bytes = client
                    .download(media, &(std::sync::Arc::new(|_, _| {}) as _))
                    .await
                    .map_err(err)?;
                let name = if media.name.is_empty() {
                    format!("{id}-{i}")
                } else {
                    media.name.clone()
                };
                let path = std::path::Path::new(dir).join(name);
                std::fs::write(&path, &bytes).map_err(|e| e.to_string())?;
                println!("  saved {} ({} bytes)", path.display(), bytes.len());
            }
        }
        "read" => client.mark_read(chat, &[rest.to_owned()]).map_err(err)?,
        "history" => {
            let page = client.history(chat, None, 20).await.map_err(err)?;
            for m in &page.messages {
                print_message(m);
            }
        }
        "chats" => print_chats(client),
        "mute" | "unmute" => client.set_muted(chat, verb == "mute").await.map_err(err)?,
        "archive" | "unarchive" => client
            .set_archived(chat, verb == "archive")
            .await
            .map_err(err)?,
        "unread" | "markread" => client
            .set_read(chat, verb == "markread")
            .await
            .map_err(err)?,
        "typing" | "stoptyping" => client.typing(chat, verb == "typing").map_err(err)?,
        "edit" => {
            let (target, text) = rest.split_once(' ').ok_or("edit MSG TEXT")?;
            let m = client.edit(chat, target, text).await.map_err(err)?;
            print_message(&m);
        }
        "unsend" => client.unsend(chat, &[rest.to_owned()]).await.map_err(err)?,
        "deletechat" => client.delete_chat(chat).await.map_err(err)?,
        "requests" => println!("{} requests", client.requests().len()),
        _ => return Err(format!("unknown command {verb}")),
    }
    Ok(())
}
