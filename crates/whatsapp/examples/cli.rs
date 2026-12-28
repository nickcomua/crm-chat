//! Drives a WhatsApp account from a terminal.
//!
//! ```text
//! cargo run -p crm-chat-whatsapp --example cli -- [--account NAME] [--dir PATH] [--phone DIGITS] [COMMAND …]
//! ```
//!
//! The account lives in `~/.local/share/crm-chat-dev/whatsapp/NAME/`
//! (`--dir` overrides it). It connects, links the account if it is not
//! linked yet (a QR code in the terminal and in `qr.png` there; with
//! `--phone`, also an 8-character code to type on the phone), prints every
//! update, and runs commands: the one on the command line (then exits), or
//! one per line from standard input. Commands:
//!
//! - `chats`: the chat list, numbered; a number stands for its chat below,
//!   and so does `+PHONE` for a dialog (to write first to someone new).
//! - `history CHAT [COUNT]`: the newest messages kept, oldest first.
//! - `older CHAT`: asks the phone for older messages of the chat.
//! - `send CHAT TEXT…`, `reply CHAT MESSAGE TEXT…`, `react CHAT MESSAGE EMOJI`
//!   (`react CHAT MESSAGE -` takes the reaction back).
//! - `photo CHAT PATH [CAPTION…]`, `file CHAT PATH [CAPTION…]`, `voice CHAT PATH`.
//! - `download CHAT MESSAGE`: into `downloads/` in the account's directory.
//! - `wait SECONDS`, `relogin` (new QR codes), `relink` (after a logout),
//!   `logout`, `quit`.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::Duration;

use crm_chat_whatsapp::{
    qr, Chat, ChatKind, Connection, LoginStep, Media, MediaKind, Message, Options, Receipt,
    Showing, Update, WhatsApp,
};
use tokio::io::AsyncBufReadExt;
use tokio::time::Instant;

struct Args {
    dir: PathBuf,
    phone: Option<String>,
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
    let mut phone = None;
    let mut command = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--account" => account = args.next().expect("--account NAME"),
            "--dir" => dir = Some(PathBuf::from(args.next().expect("--dir PATH"))),
            "--phone" => phone = Some(args.next().expect("--phone DIGITS")),
            _ => command.push(arg),
        }
    }
    let dir = dir.unwrap_or_else(|| data_home().join("crm-chat-dev/whatsapp").join(&account));
    Args {
        dir,
        phone,
        command,
    }
}

#[tokio::main]
async fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn"))
        .target(env_logger::Target::Stderr)
        .init();
    let args = parse_args();
    if let Err(error) = run(args).await {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

enum Flow {
    Continue,
    Wait(Duration),
    Quit,
}

struct Cli {
    whatsapp: WhatsApp,
    dir: PathBuf,
    /// The chat ids of the last `chats` list, by number.
    numbered: Vec<String>,
}

async fn run(args: Args) -> Result<(), String> {
    println!("account directory: {}", args.dir.display());
    let (whatsapp, mut updates) = WhatsApp::open(
        &args.dir,
        Options {
            pair_phone: args.phone.clone(),
        },
    )
    .await
    .map_err(|error| error.to_string())?;
    let mut cli = Cli {
        whatsapp,
        dir: args.dir.clone(),
        numbered: Vec::new(),
    };
    let one_shot = !args.command.is_empty();
    let mut queue: VecDeque<String> = VecDeque::new();
    if one_shot {
        queue.push_back(args.command.join(" "));
    }
    let mut lines = tokio::io::BufReader::new(tokio::io::stdin()).lines();
    let mut input_done = one_shot;
    let mut ready = false;
    let mut paused_until = Instant::now();
    let mut linger: Option<Instant> = None;
    let ctrl_c = tokio::signal::ctrl_c();
    tokio::pin!(ctrl_c);
    'session: loop {
        while ready && Instant::now() >= paused_until {
            let Some(line) = queue.pop_front() else {
                break;
            };
            println!("> {line}");
            match cli.command(&line).await {
                Ok(Flow::Continue) => {}
                Ok(Flow::Wait(duration)) => paused_until = Instant::now() + duration,
                Ok(Flow::Quit) => break 'session,
                Err(error) => println!("error: {error}"),
            }
        }
        if input_done && queue.is_empty() && ready && Instant::now() >= paused_until {
            // Stay a little to print what follows (receipts, echoes).
            let until = *linger.get_or_insert_with(|| Instant::now() + Duration::from_secs(3));
            if Instant::now() >= until {
                break;
            }
        }
        tokio::select! {
            update = updates.recv() => {
                let Some(update) = update else { break };
                if matches!(update, Update::Connection(Connection::Ready)) {
                    ready = true;
                }
                if matches!(update, Update::Connection(Connection::LoggedOut { .. } | Connection::Replaced | Connection::Banned { .. } | Connection::Outdated | Connection::Refused { .. })) && one_shot {
                    print_update(&update);
                    break;
                }
                print_update(&update);
            }
            line = lines.next_line(), if !input_done => match line {
                Ok(Some(line)) if !line.trim().is_empty() => queue.push_back(line),
                Ok(Some(_)) => {}
                Ok(None) | Err(_) => input_done = true,
            },
            _ = tokio::time::sleep(Duration::from_millis(250)) => {}
            _ = &mut ctrl_c => break,
        }
    }
    cli.whatsapp.close().await;
    Ok(())
}

impl Cli {
    fn chat_id(&self, word: Option<&String>) -> Result<String, String> {
        let word = word.ok_or("which chat?")?;
        if word.starts_with('+') {
            return crm_chat_whatsapp::dialog_id(word)
                .ok_or_else(|| format!("not a phone number: {word}"));
        }
        match word.parse::<usize>() {
            Ok(number) if number >= 1 && number <= self.numbered.len() => {
                Ok(self.numbered[number - 1].clone())
            }
            Ok(_) if !word.contains('@') => {
                Err(format!("no chat {word} in the last list; run chats"))
            }
            _ => Ok(word.clone()),
        }
    }

    async fn command(&mut self, line: &str) -> Result<Flow, String> {
        let words: Vec<String> = line.split_whitespace().map(str::to_owned).collect();
        let rest = |from: usize| {
            words
                .get(from..)
                .map(|words| words.join(" "))
                .unwrap_or_default()
        };
        let wa = &self.whatsapp;
        match words.first().map(String::as_str) {
            Some("chats") => {
                let chats = wa.chats().map_err(|error| error.to_string())?;
                self.numbered = chats.iter().map(|chat| chat.id.clone()).collect();
                for (number, chat) in chats.iter().enumerate() {
                    println!("{:>4}. {}", number + 1, chat_line(chat));
                }
            }
            Some("history") => {
                let chat = self.chat_id(words.get(1))?;
                let count = words
                    .get(2)
                    .and_then(|count| count.parse().ok())
                    .unwrap_or(20);
                let messages = wa
                    .history(&chat, None, count)
                    .map_err(|error| error.to_string())?;
                for message in messages.iter().rev() {
                    println!("  {}", message_line(message));
                }
            }
            Some("older") => {
                let chat = self.chat_id(words.get(1))?;
                let asked = wa
                    .load_older(&chat)
                    .await
                    .map_err(|error| error.to_string())?;
                println!(
                    "{}",
                    if asked {
                        "asked for older messages"
                    } else {
                        "nothing older"
                    }
                );
            }
            Some("send") => {
                let chat = self.chat_id(words.get(1))?;
                let message = wa
                    .send_text(&chat, &rest(2), None, None)
                    .await
                    .map_err(|error| error.to_string())?;
                println!("sent {}", message.id);
            }
            Some("reply") => {
                let chat = self.chat_id(words.get(1))?;
                let to = words.get(2).ok_or("which message?")?;
                let message = wa
                    .send_text(&chat, &rest(3), Some(to), None)
                    .await
                    .map_err(|error| error.to_string())?;
                println!("sent {}", message.id);
            }
            Some("react") => {
                let chat = self.chat_id(words.get(1))?;
                let to = words.get(2).ok_or("which message?")?;
                let emoji = match words.get(3).map(String::as_str) {
                    Some("-") | None => "",
                    Some(emoji) => emoji,
                };
                wa.react(&chat, to, emoji)
                    .await
                    .map_err(|error| error.to_string())?;
            }
            Some(kind @ ("photo" | "file" | "voice")) => {
                let chat = self.chat_id(words.get(1))?;
                let path = PathBuf::from(words.get(2).ok_or("which file?")?);
                let caption = rest(3);
                let sent = match kind {
                    "photo" => {
                        let showing = Showing {
                            caption: &caption,
                            ..Showing::default()
                        };
                        wa.send_photo(&chat, &path, &showing).await
                    }
                    "file" => wa.send_file(&chat, &path, &caption, None).await,
                    _ => wa.send_voice(&chat, &path, Vec::new(), None).await,
                }
                .map_err(|error| error.to_string())?;
                println!("sent {}", sent.id);
            }
            Some("download") => {
                let chat = self.chat_id(words.get(1))?;
                let message = words.get(2).ok_or("which message?")?;
                let path = wa
                    .download(&chat, message, &self.dir.join("downloads"))
                    .await
                    .map_err(|error| error.to_string())?;
                println!("saved {}", path.display());
            }
            Some("wait") => {
                let seconds = words
                    .get(1)
                    .and_then(|seconds| seconds.parse().ok())
                    .unwrap_or(5);
                return Ok(Flow::Wait(Duration::from_secs(seconds)));
            }
            Some("relogin") => wa.login_again().await.map_err(|error| error.to_string())?,
            Some("relink") => wa.relink().await.map_err(|error| error.to_string())?,
            Some("logout") => wa.logout().await.map_err(|error| error.to_string())?,
            Some("quit") | Some("exit") => return Ok(Flow::Quit),
            Some(other) => return Err(format!("unknown command {other}")),
            None => {}
        }
        Ok(Flow::Continue)
    }
}

fn print_update(update: &Update) {
    match update {
        Update::Login(LoginStep::Qr {
            link,
            png,
            expires_in,
        }) => {
            match qr::terminal(link) {
                Ok(code) => println!("{code}"),
                Err(error) => println!("(cannot draw the QR code here: {error})"),
            }
            println!("QR code (valid {expires_in} s): {}", png.display());
            println!("  link text: {link}");
            println!(
                "  Scan it: WhatsApp on the phone → Settings → Linked devices → Link a device."
            );
        }
        Update::Login(LoginStep::PairCode { code, expires_in }) => {
            println!("pairing code (valid {expires_in} s): {code}");
            println!(
                "  On the phone: Linked devices → Link a device → Link with phone number instead."
            );
        }
        Update::Login(LoginStep::QrExpired) => {
            println!("the QR codes ran out; type relogin for new ones");
        }
        Update::Login(LoginStep::LoggedIn { account }) => {
            println!(
                "linked: {} {} ({})",
                account.phone, account.name, account.id
            );
        }
        Update::Login(LoginStep::Failed { error }) => println!("linking failed: {error}"),
        Update::Connection(connection) => println!("connection: {connection:?}"),
        Update::Notice { text } => println!("notice: {text}"),
        Update::Message { message } => println!("[{}] {}", message.chat_id, message_line(message)),
        Update::Sent { message } => {
            println!("[{}] sent {}", message.chat_id, message_line(message))
        }
        Update::Edited {
            chat_id,
            message_id,
            text,
            ..
        } => println!("[{chat_id}] {message_id} edited: {text}"),
        Update::Played {
            chat_id,
            message_ids,
        } => println!("[{chat_id}] played: {}", message_ids.join(", ")),
        Update::Rules { chat_id } => println!("[{chat_id}] what may be written changed"),
        Update::Views {
            chat_id,
            message_id,
            views,
        } => println!("[{chat_id}] {views} saw {message_id}"),
        Update::Pinned {
            chat_id,
            message_id,
            pinned,
        } => println!("[{chat_id}] {message_id} pinned: {pinned}"),
        Update::Extras { message } => println!(
            "[{}] {} starred: {}, {} rows of buttons",
            message.chat_id,
            message.id,
            message.starred,
            message.buttons.len()
        ),
        Update::Media { message } => {
            println!("[{}] the pack of {} is known", message.chat_id, message.id)
        }
        Update::Poll {
            chat_id,
            message_id,
            poll,
        } => println!("[{chat_id}] {message_id} has {} votes", poll.total),
        Update::Deleted {
            chat_id,
            message_ids,
            kept,
        } => println!(
            "[{chat_id}] deleted{}: {}",
            if *kept { " (kept)" } else { "" },
            message_ids.join(", ")
        ),
        Update::Reactions {
            chat_id,
            message_id,
            reactions,
        } => {
            let reactions: Vec<String> = reactions
                .iter()
                .map(|reaction| {
                    format!(
                        "{}×{}{}",
                        reaction.emoji,
                        reaction.count,
                        if reaction.chosen { "*" } else { "" }
                    )
                })
                .collect();
            println!(
                "[{chat_id}] {message_id} reactions: {}",
                reactions.join(" ")
            );
        }
        Update::Receipt {
            chat_id,
            message_ids,
            receipt,
        } => {
            println!("[{chat_id}] {receipt:?}: {}", message_ids.join(", "));
        }
        Update::Chat { chat } => println!("chat: {}", chat_line(chat)),
        Update::Statuses => println!("who has status updates changed"),
        Update::Expired {
            chat_id,
            message_ids,
        } => println!("[{chat_id}] expired: {}", message_ids.join(", ")),
        Update::ChatRemoved { chat_id } => println!("chat removed: {chat_id}"),
        Update::Folders { folders } => println!("lists: {}", folders.len()),
        Update::History {
            chats,
            messages,
            progress,
        } => match progress {
            Some(progress) => println!("history: {chats} chats, {messages} messages ({progress}%)"),
            None => println!("history: {chats} chats, {messages} messages"),
        },
        Update::Progress {
            file_id,
            done,
            total,
            upload,
        } => {
            let way = if *upload { "up" } else { "down" };
            println!("file {file_id}: {done} of {total} bytes {way}");
        }
        Update::Activity {
            chat_id,
            sender,
            activity,
            ..
        } => println!("[{chat_id}] {sender}: {activity:?}"),
        Update::Presence {
            chat_id,
            online,
            last_seen,
        } => println!("[{chat_id}] online: {online}, last seen {last_seen:?}"),
    }
}

fn kind_word(kind: ChatKind) -> &'static str {
    match kind {
        ChatKind::Dialog => "dialog",
        ChatKind::Group => "group",
        ChatKind::Channel => "channel",
        ChatKind::Saved => "saved",
    }
}

fn chat_line(chat: &Chat) -> String {
    let mut flags = Vec::new();
    if chat.pinned {
        flags.push("pinned".to_owned());
    }
    if chat.archived {
        flags.push("archived".to_owned());
    }
    if chat.muted {
        flags.push("muted".to_owned());
    }
    if chat.unread > 0 || chat.marked_unread {
        flags.push(format!("{} unread", chat.unread));
    }
    if !chat.listed() {
        flags.push("in no list".to_owned());
    }
    if let Some(community) = &chat.community {
        flags.push(format!("in {community}"));
    }
    format!(
        "[{}] {} ({}) {} {}{}",
        kind_word(chat.kind),
        chat.title,
        chat.id,
        when(chat.date),
        if flags.is_empty() {
            String::new()
        } else {
            format!("[{}] ", flags.join(", "))
        },
        chat.text.lines().next().unwrap_or("")
    )
}

fn media_word(media: &Media) -> String {
    let kind = match media.kind {
        MediaKind::Photo => "photo",
        MediaKind::Video => "video",
        MediaKind::Animation => "gif",
        MediaKind::Sticker => "sticker",
        MediaKind::Voice => "voice",
        MediaKind::VideoNote => "video message",
        MediaKind::Audio => "audio",
        MediaKind::Document => "file",
    };
    let mut parts = vec![kind.to_owned()];
    if media.width > 0 {
        parts.push(format!("{}x{}", media.width, media.height));
    }
    if media.duration > 0 {
        parts.push(format!("{} s", media.duration));
    }
    if !media.name.is_empty() {
        parts.push(media.name.clone());
    }
    parts.push(format!("{} B", media.size));
    format!("[{}]", parts.join(" "))
}

fn message_line(message: &Message) -> String {
    let who = if message.outgoing {
        "me".to_owned()
    } else {
        message
            .sender
            .as_ref()
            .map(|sender| sender.name.clone())
            .unwrap_or_else(|| "them".into())
    };
    let mut parts = vec![format!("{} {} {}:", message.id, when(message.date), who)];
    if let Some(reply) = &message.reply {
        parts.push(format!(
            "(↪ {} {}: {})",
            reply.message_id,
            reply.sender,
            reply.text.lines().next().unwrap_or("")
        ));
    }
    if let Some(media) = &message.media {
        parts.push(media_word(media));
    }
    if let Some(kind) = &message.unsupported {
        parts.push(format!("[{kind}]"));
    }
    if !message.text.is_empty() {
        parts.push(message.text.clone());
    }
    if message.edited {
        parts.push("(edited)".into());
    }
    if message.deleted {
        parts.push("(deleted)".into());
    }
    if message.forwarded {
        parts.push("(forwarded)".into());
    }
    if message.outgoing && message.receipt != Receipt::None {
        parts.push(format!("({:?})", message.receipt));
    }
    for reaction in &message.reactions {
        parts.push(format!("{}×{}", reaction.emoji, reaction.count));
    }
    parts.join(" ")
}

/// A Unix time as `YYYY-MM-DD HH:MM` (UTC).
fn when(seconds: i64) -> String {
    let days = seconds.div_euclid(86_400);
    let minutes = seconds.rem_euclid(86_400) / 60;
    // Howard Hinnant's days-to-civil.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}",
        minutes / 60,
        minutes % 60
    )
}
