//! A live test between two linked WhatsApp accounts, A and B, in one
//! process.
//!
//! ```text
//! cargo run -p crm-chat-whatsapp --example live_pair -- --a DIR --b DIR --media DIR [STEP …]
//! ```
//!
//! `DIR`s are account directories the CLI example linked. `--media` holds
//! `photo.png`, `notes.txt` and `voice.ogg` (Ogg Opus) to send. Steps, in
//! this order when none is given: `state`, `text`, `reply`, `react`,
//! `photo`, `file`, `voice`, `saved`, `history`, `older`, `receipts`; also
//! `older-b` (B's phone instead of A's) and
//! `watch SECONDS` (print the pair's updates while someone edits or deletes
//! on a phone).
//!
//! Safety: either account may be a real one. The test writes only to the
//! dialog between A and B and to each account's Saved Messages, refuses any
//! other chat, never downloads media from another chat, and prints only
//! those chats' updates (other chats are counted, not shown).

use std::path::{Path, PathBuf};
use std::time::Duration;

use crm_chat_whatsapp::{
    ChatKind, Connection, MediaKind, Message, Options, Showing, Update, WhatsApp,
};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::Instant;

const WAIT: Duration = Duration::from_secs(45);
/// Between steps, so the accounts act at a human pace.
const PAUSE: Duration = Duration::from_secs(4);

struct Side {
    name: &'static str,
    whatsapp: WhatsApp,
    updates: UnboundedReceiver<Update>,
    /// The dialog with the other account.
    peer: String,
    /// This account's Saved Messages.
    saved: String,
    /// Updates about chats outside the pair: counted, never shown.
    elsewhere: usize,
}

fn chat_of(update: &Update) -> Option<&str> {
    match update {
        Update::Message { message }
        | Update::Sent { message }
        | Update::Extras { message }
        | Update::Media { message } => Some(&message.chat_id),
        Update::Edited { chat_id, .. }
        | Update::Views { chat_id, .. }
        | Update::Poll { chat_id, .. }
        | Update::Pinned { chat_id, .. }
        | Update::Rules { chat_id }
        | Update::Played { chat_id, .. }
        | Update::Deleted { chat_id, .. }
        | Update::Expired { chat_id, .. }
        | Update::Reactions { chat_id, .. }
        | Update::Receipt { chat_id, .. }
        | Update::Activity { chat_id, .. }
        | Update::Presence { chat_id, .. }
        | Update::ChatRemoved { chat_id } => Some(chat_id),
        Update::Chat { chat } => Some(&chat.id),
        Update::Login(_)
        | Update::Statuses
        | Update::Connection(_)
        | Update::Notice { .. }
        | Update::Folders { .. }
        | Update::History { .. }
        | Update::Progress { .. } => None,
    }
}

impl Side {
    fn allowed(&self, chat: &str) -> bool {
        chat == self.peer || chat == self.saved
    }

    fn guard(&self, chat: &str) -> String {
        assert!(
            self.allowed(chat),
            "{}: refusing to touch a chat outside the pair",
            self.name
        );
        chat.to_owned()
    }

    fn show(&mut self, update: &Update) {
        match chat_of(update) {
            Some(chat) if !self.allowed(chat) => self.elsewhere += 1,
            Some(chat) => {
                let label = if chat == self.peer { "pair" } else { "saved" };
                println!("  {} {label}: {}", self.name, describe(update));
            }
            None => println!("  {}: {}", self.name, describe(update)),
        }
    }

    /// Waits for an update `wanted` accepts, showing the pair's updates on
    /// the way.
    async fn wait_for(
        &mut self,
        what: &str,
        wanted: impl Fn(&Update) -> bool,
    ) -> Result<Update, String> {
        let deadline = Instant::now() + WAIT;
        loop {
            let update = tokio::time::timeout_at(deadline, self.updates.recv())
                .await
                .map_err(|_| format!("{}: no {what} within {} s", self.name, WAIT.as_secs()))?
                .ok_or_else(|| format!("{}: updates ended", self.name))?;
            self.show(&update);
            let relevant = chat_of(&update).is_none_or(|chat| self.allowed(chat));
            if relevant && wanted(&update) {
                return Ok(update);
            }
        }
    }

    /// Shows what arrives for a while.
    async fn drain(&mut self, duration: Duration) {
        let deadline = Instant::now() + duration;
        while let Ok(Some(update)) = tokio::time::timeout_at(deadline, self.updates.recv()).await {
            self.show(&update);
        }
    }
}

fn describe(update: &Update) -> String {
    match update {
        Update::Message { message } => format!("message {}", message_line(message)),
        Update::Sent { message } => format!("sent {}", message_line(message)),
        Update::Edited {
            message_id, text, ..
        } => format!("edited {message_id}: {text}"),
        Update::Played { message_ids, .. } => format!("played {}", message_ids.join(", ")),
        Update::Rules { .. } => "what may be written changed".to_owned(),
        Update::Views {
            message_id, views, ..
        } => format!("{views} saw {message_id}"),
        Update::Pinned {
            message_id, pinned, ..
        } => format!("pinned {message_id}: {pinned}"),
        Update::Extras { message } => format!("starred {}: {}", message.id, message.starred),
        Update::Media { message } => format!("the pack of {} is known", message.id),
        Update::Poll {
            message_id, poll, ..
        } => format!("{} votes on {message_id}", poll.total),
        Update::Deleted { message_ids, .. } => format!("deleted {}", message_ids.join(", ")),
        Update::Expired { message_ids, .. } => format!("expired {}", message_ids.join(", ")),
        Update::Activity {
            sender, activity, ..
        } => format!("{sender}: {activity:?}"),
        Update::Presence {
            online, last_seen, ..
        } => format!("online: {online}, last seen {last_seen:?}"),
        Update::Reactions {
            message_id,
            reactions,
            ..
        } => format!(
            "reactions on {message_id}: {}",
            reactions
                .iter()
                .map(|r| format!(
                    "{}×{}{}",
                    r.emoji,
                    r.count,
                    if r.chosen { " (mine)" } else { "" }
                ))
                .collect::<Vec<_>>()
                .join(" ")
        ),
        Update::Receipt {
            message_ids,
            receipt,
            ..
        } => format!("{receipt:?}: {}", message_ids.join(", ")),
        Update::Chat { chat } => format!("chat row: {:?}, unread {}", chat.kind, chat.unread),
        Update::Statuses => "who has status updates changed".into(),
        Update::ChatRemoved { .. } => "chat removed".into(),
        Update::Folders { folders } => format!("{} lists", folders.len()),
        Update::History {
            chats,
            messages,
            progress,
        } => {
            format!("history chunk: {chats} chats, {messages} messages, progress {progress:?}")
        }
        Update::Notice { text } => format!("notice: {text}"),
        Update::Progress {
            file_id,
            done,
            total,
            upload,
        } => format!("file {file_id}: {done} of {total} bytes (upload: {upload})"),
        Update::Connection(connection) => format!("connection {connection:?}"),
        Update::Login(step) => format!("login {step:?}"),
    }
}

fn message_line(message: &Message) -> String {
    let mut line = format!(
        "{} {} {:?}",
        message.id,
        if message.outgoing { "out" } else { "in" },
        message.text
    );
    if let Some(media) = &message.media {
        line += &format!(
            " [{:?} {} {}x{} {} s {} B {}]",
            media.kind,
            media.mime,
            media.width,
            media.height,
            media.duration,
            media.size,
            media.name
        );
    }
    if let Some(reply) = &message.reply {
        line += &format!(" (reply to {})", reply.message_id);
    }
    if message.edited {
        line += " (edited)";
    }
    if message.deleted {
        line += " (deleted)";
    }
    line += &format!(" {:?}", message.receipt);
    line
}

fn is_ready(update: &Update) -> bool {
    matches!(update, Update::Connection(Connection::Ready))
}

fn arg(args: &[String], name: &str) -> Option<PathBuf> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .map(PathBuf::from)
}

async fn open(
    name: &'static str,
    dir: &Path,
) -> Result<(WhatsApp, UnboundedReceiver<Update>), String> {
    WhatsApp::open(dir, Options::default())
        .await
        .map_err(|error| format!("{name}: {error}"))
}

#[tokio::main]
async fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("error"))
        .target(env_logger::Target::Stderr)
        .init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(dir_a), Some(dir_b), Some(media)) =
        (arg(&args, "--a"), arg(&args, "--b"), arg(&args, "--media"))
    else {
        eprintln!("usage: live_pair --a DIR --b DIR --media DIR [STEP …]");
        std::process::exit(2);
    };
    let mut steps: Vec<String> = Vec::new();
    let mut skip = false;
    for (i, a) in args.iter().enumerate() {
        if skip {
            skip = false;
            continue;
        }
        if a.starts_with("--") {
            skip = true;
            continue;
        }
        if i > 0 && args[i - 1] == "watch" {
            continue;
        }
        steps.push(a.clone());
    }
    let watch_seconds = args
        .iter()
        .position(|a| a == "watch")
        .and_then(|i| args.get(i + 1))
        .and_then(|s| s.parse().ok())
        .unwrap_or(120);
    if steps.is_empty() {
        steps = [
            "state", "text", "reply", "react", "photo", "file", "voice", "saved", "history",
            "older", "receipts",
        ]
        .map(String::from)
        .to_vec();
    }
    match run(&dir_a, &dir_b, &media, &steps, watch_seconds).await {
        Ok(0) => println!("ALL PASSED"),
        Ok(failed) => {
            println!("{failed} FAILED");
            std::process::exit(1);
        }
        Err(error) => {
            println!("ERROR: {error}");
            std::process::exit(1);
        }
    }
}

struct Pair {
    a: Side,
    b: Side,
    media: PathBuf,
    /// The text A sent in `text`, which later steps answer.
    first: Option<String>,
    /// B's reply from `reply`.
    reply: Option<String>,
}

async fn run(
    dir_a: &Path,
    dir_b: &Path,
    media: &Path,
    steps: &[String],
    watch_seconds: u64,
) -> Result<usize, String> {
    let (wa_a, rx_a) = open("A", dir_a).await?;
    let (wa_b, rx_b) = open("B", dir_b).await?;
    let mut a = Side {
        name: "A",
        whatsapp: wa_a,
        updates: rx_a,
        peer: String::new(),
        saved: String::new(),
        elsewhere: 0,
    };
    let mut b = Side {
        name: "B",
        whatsapp: wa_b,
        updates: rx_b,
        peer: String::new(),
        saved: String::new(),
        elsewhere: 0,
    };
    // Nothing is shown before the pair's chats are known.
    let a_ready = wait_quietly(&mut a).await?;
    let b_ready = wait_quietly(&mut b).await?;
    let account_a = a.whatsapp.account().ok_or("A is not linked")?;
    let account_b = b.whatsapp.account().ok_or("B is not linked")?;
    a.peer = account_b.id.clone();
    a.saved = account_a.id.clone();
    b.peer = account_a.id.clone();
    b.saved = account_b.id.clone();
    println!("A and B connected ({a_ready} and {b_ready} updates before Ready); catching up");
    a.drain(Duration::from_secs(8)).await;
    b.drain(Duration::from_secs(2)).await;

    let mut pair = Pair {
        a,
        b,
        media: media.to_owned(),
        first: None,
        reply: None,
    };
    let mut failed = 0;
    for step in steps {
        println!("== {step}");
        let result = match step.as_str() {
            "state" => pair.state(),
            "text" => pair.text().await,
            "reply" => pair.reply().await,
            "react" => pair.react().await,
            "photo" => pair.photo().await,
            "file" => pair.file().await,
            "voice" => pair.voice().await,
            "saved" => pair.saved().await,
            "history" => pair.history(),
            "older" => pair.older(true).await,
            "older-b" => pair.older(false).await,
            "receipts" => pair.receipts().await,
            "watch" => {
                pair.watch(Duration::from_secs(watch_seconds)).await;
                Ok(())
            }
            other => Err(format!("unknown step {other}")),
        };
        match result {
            Ok(()) => println!("PASS {step}"),
            Err(error) => {
                failed += 1;
                println!("FAIL {step}: {error}");
            }
        }
        tokio::time::sleep(PAUSE).await;
    }
    println!(
        "updates about other chats (not shown): A {}, B {}",
        pair.a.elsewhere, pair.b.elsewhere
    );
    pair.a.whatsapp.close().await;
    pair.b.whatsapp.close().await;
    Ok(failed)
}

/// Waits for Ready without showing anything (the pair is not known yet).
async fn wait_quietly(side: &mut Side) -> Result<usize, String> {
    let deadline = Instant::now() + WAIT;
    let mut before = 0;
    loop {
        let update = tokio::time::timeout_at(deadline, side.updates.recv())
            .await
            .map_err(|_| format!("{} did not connect", side.name))?
            .ok_or("updates ended")?;
        if is_ready(&update) {
            return Ok(before);
        }
        if let Update::Connection(
            connection @ (Connection::LoggedOut { .. }
            | Connection::Replaced
            | Connection::Banned { .. }
            | Connection::Outdated
            | Connection::Refused { .. }),
        ) = &update
        {
            return Err(format!("{}: {connection:?}", side.name));
        }
        if let Update::Login(step) = &update {
            return Err(format!("{} is not linked: {step:?}", side.name));
        }
        before += 1;
    }
}

fn same_file(a: &Path, b: &Path) -> Result<(), String> {
    let left = std::fs::read(a).map_err(|e| format!("{}: {e}", a.display()))?;
    let right = std::fs::read(b).map_err(|e| format!("{}: {e}", b.display()))?;
    if left == right {
        Ok(())
    } else {
        Err(format!(
            "{} differs from {} ({} vs {} bytes)",
            b.display(),
            a.display(),
            right.len(),
            left.len()
        ))
    }
}

fn incoming(chat: &str, id: &str) -> impl Fn(&Update) -> bool {
    let (chat, id) = (chat.to_owned(), id.to_owned());
    move |update| matches!(update, Update::Message { message } if message.chat_id == chat && message.id == id)
}

impl Pair {
    fn state(&mut self) -> Result<(), String> {
        for side in [&self.a, &self.b] {
            for (label, chat) in [("pair", &side.peer), ("saved", &side.saved)] {
                match side.whatsapp.chat(chat) {
                    Ok(row) => {
                        let messages = side
                            .whatsapp
                            .history(chat, None, 1000)
                            .map_err(|e| e.to_string())?;
                        println!(
                            "  {} {label}: {:?}, {} messages kept",
                            side.name,
                            row.kind,
                            messages.len()
                        );
                        if label == "pair" {
                            for message in messages.iter().rev() {
                                println!("    {}", message_line(message));
                            }
                        }
                    }
                    Err(_) => println!("  {} {label}: no chat yet", side.name),
                }
            }
        }
        Ok(())
    }

    async fn text(&mut self) -> Result<(), String> {
        let chat = self.a.guard(&self.a.peer.clone());
        let sent = self
            .a
            .whatsapp
            .send_text(&chat, "crm-chat live test: a text from A", None, None)
            .await
            .map_err(|e| e.to_string())?;
        println!("  A sent {}", sent.id);
        let peer = self.b.peer.clone();
        let got = self
            .b
            .wait_for("A's text", incoming(&peer, &sent.id))
            .await?;
        let Update::Message { message } = got else {
            unreachable!()
        };
        if message.text != sent.text || message.outgoing {
            return Err(format!("B got {:?}", message_line(&message)));
        }
        let kind = self.b.whatsapp.chat(&peer).map_err(|e| e.to_string())?.kind;
        if kind != ChatKind::Dialog {
            return Err(format!("B keeps the pair as {kind:?}"));
        }
        let id = sent.id.clone();
        self.a
            .wait_for("a delivery receipt", move |u| {
                matches!(u, Update::Receipt { message_ids, .. } if message_ids.contains(&id))
            })
            .await?;
        self.first = Some(sent.id);
        Ok(())
    }

    async fn reply(&mut self) -> Result<(), String> {
        let first = self.first.clone().ok_or("needs the text step")?;
        let chat = self.b.guard(&self.b.peer.clone());
        let sent = self
            .b
            .whatsapp
            .send_text(&chat, "crm-chat live test: B replies", Some(&first), None)
            .await
            .map_err(|e| e.to_string())?;
        let peer = self.a.peer.clone();
        let got = self
            .a
            .wait_for("B's reply", incoming(&peer, &sent.id))
            .await?;
        let Update::Message { message } = got else {
            unreachable!()
        };
        match &message.reply {
            Some(reply) if reply.message_id == first => {
                println!("  A sees the quote: {:?} by {:?}", reply.text, reply.sender);
            }
            other => return Err(format!("A got the reply without the quote: {other:?}")),
        }
        self.reply = Some(sent.id);
        Ok(())
    }

    async fn react(&mut self) -> Result<(), String> {
        let first = self.first.clone().ok_or("needs the text step")?;
        let reply = self.reply.clone().ok_or("needs the reply step")?;
        let b_chat = self.b.guard(&self.b.peer.clone());
        self.b
            .whatsapp
            .react(&b_chat, &first, "👍")
            .await
            .map_err(|e| e.to_string())?;
        let target = first.clone();
        self.a
            .wait_for("B's 👍", move |u| {
                matches!(u, Update::Reactions { message_id, reactions, .. }
                    if *message_id == target && reactions.iter().any(|r| r.emoji == "👍" && r.count == 1 && !r.chosen))
            })
            .await?;
        tokio::time::sleep(PAUSE).await;
        let a_chat = self.a.guard(&self.a.peer.clone());
        self.a
            .whatsapp
            .react(&a_chat, &reply, "❤️")
            .await
            .map_err(|e| e.to_string())?;
        let target = reply.clone();
        self.b
            .wait_for("A's ❤️", move |u| {
                matches!(u, Update::Reactions { message_id, reactions, .. }
                    if *message_id == target && reactions.iter().any(|r| r.emoji == "❤️" && r.count == 1))
            })
            .await?;
        tokio::time::sleep(PAUSE).await;
        self.b
            .whatsapp
            .react(&b_chat, &first, "")
            .await
            .map_err(|e| e.to_string())?;
        let target = first.clone();
        self.a
            .wait_for("B taking 👍 back", move |u| {
                matches!(u, Update::Reactions { message_id, reactions, .. } if *message_id == target && reactions.is_empty())
            })
            .await?;
        Ok(())
    }

    async fn media(&mut self, from_a: bool, kind: MediaKind, file: &str) -> Result<(), String> {
        let path = self.media.join(file);
        let downloads = self
            .media
            .join(format!("downloads-{}", if from_a { "b" } else { "a" }));
        let (sender, receiver) = if from_a {
            (&mut self.a, &mut self.b)
        } else {
            (&mut self.b, &mut self.a)
        };
        let chat = sender.guard(&sender.peer.clone());
        let sent = match kind {
            MediaKind::Photo => {
                let showing = Showing {
                    caption: "crm-chat live test: a photo",
                    ..Showing::default()
                };
                sender.whatsapp.send_photo(&chat, &path, &showing).await
            }
            MediaKind::Voice => {
                sender
                    .whatsapp
                    .send_voice(&chat, &path, Vec::new(), None)
                    .await
            }
            _ => sender.whatsapp.send_file(&chat, &path, "", None).await,
        }
        .map_err(|e| e.to_string())?;
        println!("  {} sent {}", sender.name, message_line(&sent));
        let peer = receiver.peer.clone();
        let got = receiver
            .wait_for("the media", incoming(&peer, &sent.id))
            .await?;
        let Update::Message { message } = got else {
            unreachable!()
        };
        let media = message.media.as_ref().ok_or("arrived without media")?;
        if media.kind != kind {
            return Err(format!("arrived as {:?}", media.kind));
        }
        let chat = receiver.guard(&peer);
        let saved = receiver
            .whatsapp
            .download(&chat, &message.id, &downloads)
            .await
            .map_err(|e| e.to_string())?;
        same_file(&path, &saved)?;
        println!(
            "  {} downloaded {} byte-identical",
            receiver.name,
            saved.display()
        );
        Ok(())
    }

    async fn photo(&mut self) -> Result<(), String> {
        self.media(true, MediaKind::Photo, "photo.png").await
    }

    async fn file(&mut self) -> Result<(), String> {
        self.media(false, MediaKind::Document, "notes.txt").await
    }

    async fn voice(&mut self) -> Result<(), String> {
        self.media(true, MediaKind::Voice, "voice.ogg").await
    }

    async fn saved(&mut self) -> Result<(), String> {
        let chat = self.a.guard(&self.a.saved.clone());
        let sent = self
            .a
            .whatsapp
            .send_text(&chat, "crm-chat live test: a note to self", None, None)
            .await
            .map_err(|e| e.to_string())?;
        let row = self.a.whatsapp.chat(&chat).map_err(|e| e.to_string())?;
        if row.kind != ChatKind::Saved {
            return Err(format!("A's own chat is {:?}", row.kind));
        }
        let kept = self
            .a
            .whatsapp
            .history(&chat, None, 5)
            .map_err(|e| e.to_string())?;
        if kept.first().map(|m| &m.id) != Some(&sent.id) {
            return Err("the note is not the newest message".into());
        }
        Ok(())
    }

    fn history(&mut self) -> Result<(), String> {
        for side in [&self.a, &self.b] {
            let all = side
                .whatsapp
                .history(&side.peer, None, 1000)
                .map_err(|e| e.to_string())?;
            let first = side
                .whatsapp
                .history(&side.peer, None, 3)
                .map_err(|e| e.to_string())?;
            let last_id = first.last().ok_or("empty pair chat")?.id.clone();
            let next = side
                .whatsapp
                .history(&side.peer, Some(&last_id), 1000)
                .map_err(|e| e.to_string())?;
            let paged: Vec<&String> = first.iter().chain(next.iter()).map(|m| &m.id).collect();
            let whole: Vec<&String> = all.iter().map(|m| &m.id).collect();
            if paged != whole {
                return Err(format!("{}: pages do not add up", side.name));
            }
            if all.windows(2).any(|w| w[0].date < w[1].date) {
                return Err(format!("{}: not newest first", side.name));
            }
            println!(
                "  {}: {} messages, pages of 3 then the rest agree",
                side.name,
                all.len()
            );
        }
        Ok(())
    }

    /// Asks one side's phone for the pair's older messages and checks they
    /// arrive.
    async fn older(&mut self, on_a: bool) -> Result<(), String> {
        let side = if on_a { &mut self.a } else { &mut self.b };
        let chat = side.guard(&side.peer.clone());
        let before = side
            .whatsapp
            .history(&chat, None, 1000)
            .map_err(|e| e.to_string())?
            .len();
        let asked = side
            .whatsapp
            .load_older(&chat)
            .await
            .map_err(|e| e.to_string())?;
        println!(
            "  {} asked its phone for older messages ({before} kept): {asked}",
            side.name
        );
        if !asked {
            return Ok(());
        }
        side.wait_for("an on-demand history chunk", |u| {
            matches!(u, Update::History { .. })
        })
        .await?;
        let after = side
            .whatsapp
            .history(&chat, None, 1000)
            .map_err(|e| e.to_string())?
            .len();
        println!("  {} now keeps {after}", side.name);
        if after <= before {
            return Err("the phone's answer brought nothing older".into());
        }
        Ok(())
    }

    async fn receipts(&mut self) -> Result<(), String> {
        let rows = self
            .a
            .whatsapp
            .history(&self.a.peer, None, 50)
            .map_err(|e| e.to_string())?;
        for message in rows.iter().filter(|m| m.outgoing).take(5) {
            println!("  A's {} is {:?}", message.id, message.receipt);
        }
        self.a.drain(Duration::from_secs(5)).await;
        self.b.drain(Duration::from_secs(1)).await;
        Ok(())
    }

    async fn watch(&mut self, duration: Duration) {
        println!("  watching the pair for {} s", duration.as_secs());
        let deadline = Instant::now() + duration;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            tokio::select! {
                update = self.a.updates.recv() => match update {
                    Some(update) => self.a.show(&update),
                    None => break,
                },
                update = self.b.updates.recv() => match update {
                    Some(update) => self.b.show(&update),
                    None => break,
                },
                _ = tokio::time::sleep(left) => break,
            }
        }
    }
}
