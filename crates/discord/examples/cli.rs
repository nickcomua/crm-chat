//! Terminal CLI driving `crm-chat-discord`.
//!
//! Sessions are stored outside the repository under
//! `~/.local/share/crm-chat-dev/discord/<account>/` by default.

use std::path::PathBuf;

use clap::{Parser, Subcommand};
use crm_chat_discord::{
    probe_unauthenticated, render_qr_terminal, ChatKind, Client, LiveEvent, QrLoginEvent,
};

#[derive(Debug, Parser)]
#[command(
    name = "discord-cli",
    about = "crm-chat Discord user-account CLI (Dialogs, Groups, Forums & Topics)"
)]
struct Args {
    /// Local account slot name (used under ~/.local/share/crm-chat-dev/discord/<account>/).
    #[arg(long, default_value = "account1")]
    account: String,

    /// Explicit session directory (overrides --account).
    #[arg(long)]
    session_dir: Option<PathBuf>,

    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Unauthenticated connectivity check (build number, /experiments, anonymous Remote Auth QR handshake).
    Probe,

    /// Log in via Discord QR Remote Auth v2 (scan with the Discord phone app).
    Login {
        /// Path to write the QR code PNG (defaults to <session-dir>/qr.png).
        #[arg(long)]
        qr_out: Option<PathBuf>,
    },

    /// Print the logged-in account profile using the persisted session.
    Whoami,

    /// List all Dialogs, Groups, and Forums (servers with their Topic counts).
    Chats {
        /// Print full JSON output instead of human-readable table.
        #[arg(long)]
        json: bool,
    },

    /// List all readable Topics inside a Forum (Discord server).
    Topics {
        /// Forum (server) snowflake ID.
        forum_id: String,
    },

    /// Fetch paged message history (newest first) for a Dialog, Group, or Forum Topic.
    History {
        /// Dialog ID, Group ID, Topic ID, or <forum_id>~t<topic_id>.
        target_id: String,
        /// Fetch messages older than this message ID.
        #[arg(long)]
        before: Option<String>,
        /// Maximum number of messages (1..=100).
        #[arg(long, default_value_t = 25)]
        limit: u8,
    },

    /// Takes the account's own picture away.
    PictureOff,

    /// Discord's own search, asked once: how many messages it finds, and when they were sent.
    Search {
        text: String,
        /// Only this Dialog, Group or Topic; every DM and group DM without it.
        #[arg(long)]
        chat: Option<String>,
    },

    /// Stream live updates from Gateway v9 (new messages, edits, deletes, reactions, read states, typing).
    Listen {
        /// Optional Forum ID to subscribe to lazily via op 37.
        #[arg(long)]
        forum: Option<String>,
        /// Optional Topic ID inside --forum to subscribe to lazily.
        #[arg(long)]
        topic: Option<String>,
        /// Print only this chat's events (a Dialog or Group ID); other
        /// chats' events, typing and read states are dropped unseen.
        #[arg(long)]
        chat: Option<String>,
    },

    /// Send a plain text message.
    Send { target_id: String, text: String },

    /// Send a text reply to a message.
    Reply {
        target_id: String,
        message_id: String,
        text: String,
    },

    /// Edit one of this account's messages.
    Edit {
        target_id: String,
        message_id: String,
        text: String,
    },

    /// Delete a message.
    Delete {
        target_id: String,
        message_id: String,
    },

    /// Add an emoji reaction (Unicode emoji like "🔥" or custom "name:id").
    React {
        target_id: String,
        message_id: String,
        emoji: String,
    },

    /// Remove this account's emoji reaction.
    Unreact {
        target_id: String,
        message_id: String,
        emoji: String,
    },

    /// Upload and send a photo attachment.
    SendPhoto {
        target_id: String,
        path: PathBuf,
        #[arg(long)]
        caption: Option<String>,
        #[arg(long)]
        reply_to: Option<String>,
    },

    /// Upload and send any file attachment.
    SendFile {
        target_id: String,
        path: PathBuf,
        #[arg(long)]
        caption: Option<String>,
        #[arg(long)]
        reply_to: Option<String>,
    },

    /// Upload and send an OGG/Opus voice message.
    SendVoice {
        target_id: String,
        path: PathBuf,
        #[arg(long)]
        reply_to: Option<String>,
    },

    /// Download an attachment from a message (auto-refreshes expired CDN URLs).
    Download {
        target_id: String,
        message_id: String,
        /// Attachment index on the message (0-based).
        #[arg(long, default_value_t = 0)]
        index: usize,
        /// Output path (defaults to the attachment filename in the current directory).
        #[arg(long)]
        out: Option<PathBuf>,
    },

    /// Download directly from a Discord CDN attachment URL (auto-refreshes if expired).
    DownloadUrl { url: String, out: PathBuf },

    /// Mark messages up to message_id as read (ack).
    Ack {
        target_id: String,
        message_id: String,
    },

    /// Send a typing indicator.
    Typing { target_id: String },

    /// Make a JPEG or PNG file this account's picture.
    SetPicture { path: PathBuf },
}

fn default_session_dir(account: &str) -> PathBuf {
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let home = std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."));
            home.join(".local").join("share")
        });
    data_home.join("crm-chat-dev").join("discord").join(account)
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();
    let session_dir = args
        .session_dir
        .unwrap_or_else(|| default_session_dir(&args.account));

    match args.command {
        Command::Probe => {
            println!("Running unauthenticated Discord probe (BoringSSL as Chrome)...");
            let report = probe_unauthenticated().await?;
            println!("client_build_number : {}", report.client_build_number);
            println!(
                "experiments x-fp    : {}",
                report
                    .experiments_fingerprint
                    .as_deref()
                    .unwrap_or("<none>")
            );
            println!("remote-auth QR URL  : {}", report.remote_auth_qr_url);
            println!("Probe succeeded.");
        }
        Command::Login { qr_out } => {
            let qr_path = qr_out.unwrap_or_else(|| session_dir.join("qr.png"));
            println!("Session directory: {}", session_dir.display());
            println!("Starting Discord QR Remote Auth v2...");

            let qr_path_display = qr_path.clone();
            let account =
                Client::login_qr(&session_dir, Some(&qr_path), move |event| match event {
                    QrLoginEvent::Qr { url, .. } => {
                        println!();
                        println!("Scan this QR code with the Discord phone app:");
                        println!("  QR PNG : {}", qr_path_display.display());
                        println!("  QR URL : {url}");
                        println!();
                        if let Ok(art) = render_qr_terminal(&url) {
                            println!("{art}");
                        }
                        println!("Waiting for scan and confirmation on phone...");
                        let _ = std::io::Write::flush(&mut std::io::stdout());
                    }
                    QrLoginEvent::Scanned(user) => {
                        println!(
                            "QR scanned by {} (id={}). Tap 'Yes, log me in' on your phone.",
                            user.username, user.user_id
                        );
                    }
                    QrLoginEvent::Authorized(acc) => {
                        println!(
                            "Authorized as {} (@{}, id={}).",
                            acc.display_name, acc.username, acc.id
                        );
                    }
                    QrLoginEvent::Cancelled => {
                        eprintln!("Login was cancelled on the mobile device.");
                    }
                })
                .await?;

            println!(
                "Session saved in {} for {} (@{}).",
                session_dir.display(),
                account.display_name,
                account.username
            );
        }
        Command::Whoami => {
            let client = Client::open_rest(&session_dir).await?;
            let acc = client.account().await?;
            println!(
                "Account: {} (@{}, id={})",
                acc.display_name, acc.username, acc.id
            );
        }
        Command::Chats { json } => {
            let client = Client::open(&session_dir).await?;
            let chats = client.chats().await?;
            if json {
                println!("{}", serde_json::to_string_pretty(&chats)?);
            } else {
                for chat in &chats {
                    let kind = match chat.kind {
                        ChatKind::Dialog => "Dialog",
                        ChatKind::Group => "Group ",
                        ChatKind::Forum => "Forum ",
                    };
                    let unread = if chat.unread { "*" } else { " " };
                    let extra = if chat.kind == ChatKind::Forum {
                        format!(" ({} topics)", chat.topics.len())
                    } else {
                        String::new()
                    };
                    println!(
                        "[{kind}]{unread} {}  {}{extra}  (mentions={})",
                        chat.id, chat.title, chat.mentions
                    );
                }
            }
            client.disconnect();
        }
        Command::Topics { forum_id } => {
            let client = Client::open(&session_dir).await?;
            let topics = client.topics(&forum_id).await;
            if topics.is_empty() {
                println!("No topics found for forum {forum_id}.");
            } else {
                for topic in topics {
                    let unread = if topic.unread { "*" } else { " " };
                    let cat = topic.category.as_deref().unwrap_or("-");
                    println!(
                        "{unread} {}  [{cat}] #{} ({:?})  mentions={}",
                        topic.id, topic.name, topic.kind, topic.mentions
                    );
                }
            }
            client.disconnect();
        }
        Command::PictureOff => {
            let client = Client::open_rest(&session_dir).await?;
            client.set_picture(None).await?;
            println!("no picture any more");
        }
        Command::Search { text, chat } => {
            let client = Client::open_rest(&session_dir).await?;
            let found = match &chat {
                Some(chat) => client.search(chat, false, &text, None).await?,
                None => client.search_everywhere(&text).await?,
            };
            println!("{} found", found.len());
            for message in &found {
                println!("     [{}] sent at {}", message.id, message.date);
            }
        }

        Command::History {
            target_id,
            before,
            limit,
        } => {
            let client = Client::open_rest(&session_dir).await?;
            let page = client.history(&target_id, before.as_deref(), limit).await?;
            for msg in &page.messages {
                let dir = if msg.outgoing { "->" } else { "<-" };
                let edited = if msg.edited { " (edited)" } else { "" };
                println!(
                    "{dir} [{}] {} ({}){edited}: {}",
                    msg.id, msg.sender.name, msg.date, msg.text
                );
                if let Some(ref reply) = msg.reply {
                    println!(
                        "     reply to [{}] {}: {}",
                        reply.message_id, reply.sender, reply.text
                    );
                }
                for (idx, media) in msg.media.iter().enumerate() {
                    println!(
                        "     media[{idx}] {:?} {} ({}, {} bytes) url={}",
                        media.kind, media.filename, media.mime, media.size, media.url
                    );
                }
                for embed in &msg.embeds {
                    let video = embed.video.as_ref();
                    println!(
                        "     embed {} url={} site={} video={} proxied={}",
                        embed.kind,
                        embed.url.as_deref().unwrap_or("-"),
                        embed
                            .provider
                            .as_ref()
                            .and_then(|site| site.name.as_deref())
                            .unwrap_or("-"),
                        video.is_some(),
                        video.is_some_and(|video| video.proxy_url.is_some()),
                    );
                }
                if !msg.reactions.is_empty() {
                    let summary: Vec<String> = msg
                        .reactions
                        .iter()
                        .map(|r| {
                            let me = if r.chosen { "*" } else { "" };
                            format!("{}{}({})", r.emoji, me, r.count)
                        })
                        .collect();
                    println!("     reactions: {}", summary.join(" "));
                }
            }
            if let Some(next) = page.next_before {
                println!("Next older page: --before {next}");
            }
        }
        Command::Listen { forum, topic, chat } => {
            let client = Client::open(&session_dir).await?;
            let acc = client.account().await?;
            println!(
                "Listening for live updates as {} (@{}, id={})...",
                acc.display_name, acc.username, acc.id
            );
            if let Some(fid) = forum {
                client.subscribe_topic(&fid, topic.as_deref())?;
                println!("Subscribed lazily (op 37) to forum {fid} topic={topic:?}");
            }
            let mut rx = client.events()?;
            loop {
                match rx.recv().await {
                    Ok(ev) => {
                        let shown = match (chat.as_deref(), event_chat(&ev)) {
                            (Some(only), Some(of)) => only == of,
                            _ => true,
                        };
                        if shown {
                            print_live_event(&ev);
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                        eprintln!("(skipped {n} lagged events)");
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
        }
        Command::Send { target_id, text } => {
            let client = Client::open_rest(&session_dir).await?;
            let msg = client.send_text(&target_id, &text).await?;
            println!("Sent message id={}", msg.id);
        }
        Command::Reply {
            target_id,
            message_id,
            text,
        } => {
            let client = Client::open_rest(&session_dir).await?;
            let msg = client.reply_text(&target_id, &message_id, &text).await?;
            println!("Sent reply message id={}", msg.id);
        }
        Command::Edit {
            target_id,
            message_id,
            text,
        } => {
            let client = Client::open_rest(&session_dir).await?;
            let msg = client.edit_message(&target_id, &message_id, &text).await?;
            println!("Edited message id={}", msg.id);
        }
        Command::Delete {
            target_id,
            message_id,
        } => {
            let client = Client::open_rest(&session_dir).await?;
            client.delete_message(&target_id, &message_id).await?;
            println!("Deleted message id={message_id}");
        }
        Command::React {
            target_id,
            message_id,
            emoji,
        } => {
            let client = Client::open_rest(&session_dir).await?;
            client.react(&target_id, &message_id, &emoji).await?;
            println!("Added reaction {emoji} to {message_id}");
        }
        Command::Unreact {
            target_id,
            message_id,
            emoji,
        } => {
            let client = Client::open_rest(&session_dir).await?;
            client.unreact(&target_id, &message_id, &emoji).await?;
            println!("Removed reaction {emoji} from {message_id}");
        }
        Command::SendPhoto {
            target_id,
            path,
            caption,
            reply_to,
        }
        | Command::SendFile {
            target_id,
            path,
            caption,
            reply_to,
        } => {
            let client = Client::open_rest(&session_dir).await?;
            let msg = client
                .send_file_path(&target_id, &path, caption.as_deref(), reply_to.as_deref())
                .await?;
            println!(
                "Sent attachment message id={} ({} media)",
                msg.id,
                msg.media.len()
            );
        }
        Command::SendVoice {
            target_id,
            path,
            reply_to,
        } => {
            let client = Client::open_rest(&session_dir).await?;
            let msg = client
                .send_voice_path(&target_id, &path, reply_to.as_deref())
                .await?;
            println!("Sent voice message id={}", msg.id);
        }
        Command::Download {
            target_id,
            message_id,
            index,
            out,
        } => {
            let client = Client::open_rest(&session_dir).await?;
            let page = client.history(&target_id, None, 50).await?;
            let msg = page
                .messages
                .iter()
                .find(|m| m.id == message_id)
                .ok_or_else(|| format!("message {message_id} not found in recent 50 messages"))?;
            let media = msg
                .media
                .get(index)
                .ok_or_else(|| format!("message {message_id} has no media at index {index}"))?;
            let bytes = client.download_media(media).await?;
            let out_path = out.unwrap_or_else(|| PathBuf::from(&media.filename));
            tokio::fs::write(&out_path, &bytes).await?;
            println!(
                "Downloaded {} ({} bytes) -> {}",
                media.filename,
                bytes.len(),
                out_path.display()
            );
        }
        Command::DownloadUrl { url, out } => {
            let client = Client::open_rest(&session_dir).await?;
            let bytes = client.download_url(&url).await?;
            tokio::fs::write(&out, &bytes).await?;
            println!("Downloaded {} bytes -> {}", bytes.len(), out.display());
        }
        Command::Ack {
            target_id,
            message_id,
        } => {
            let client = Client::open_rest(&session_dir).await?;
            client.ack(&target_id, &message_id).await?;
            println!("Marked {target_id} read up to {message_id}");
        }
        Command::Typing { target_id } => {
            let client = Client::open_rest(&session_dir).await?;
            client.send_typing(&target_id).await?;
            println!("Sent typing indicator to {target_id}");
        }
        Command::SetPicture { path } => {
            // Discord takes it from a connected session only ("Unknown Session").
            let client = Client::open(&session_dir).await?;
            client.set_avatar(Some(&std::fs::read(&path)?)).await?;
            println!("The picture is set");
            client.disconnect();
        }
    }

    Ok(())
}

/// The chat an event belongs to; `None` for the connection's own events.
fn event_chat(event: &LiveEvent) -> Option<&str> {
    match event {
        LiveEvent::Connection { .. } | LiveEvent::Interaction { .. } | LiveEvent::Note { .. } => {
            None
        }
        LiveEvent::Message { chat_id, .. }
        | LiveEvent::Edited { chat_id, .. }
        | LiveEvent::PollVote { chat_id, .. }
        | LiveEvent::Deleted { chat_id, .. }
        | LiveEvent::ReactionAdded { chat_id, .. }
        | LiveEvent::ReactionRemoved { chat_id, .. }
        | LiveEvent::Read { chat_id, .. }
        | LiveEvent::Row { chat_id }
        | LiveEvent::TopicRows { chat_id, .. }
        | LiveEvent::Topic { chat_id, .. }
        | LiveEvent::TopicGone { chat_id, .. }
        | LiveEvent::There { chat_id }
        | LiveEvent::Rules { chat_id }
        | LiveEvent::Typing { chat_id, .. } => Some(chat_id),
    }
}

fn print_live_event(event: &LiveEvent) {
    match event {
        LiveEvent::Connection { state } => println!("[connection] {state:?}"),
        LiveEvent::Interaction { nonce, outcome } => {
            println!("[interaction] {nonce}: {outcome:?}");
        }
        LiveEvent::Message {
            chat_id,
            topic_id,
            message,
            ..
        } => println!(
            "[message] chat={chat_id} topic={topic_id:?} id={} from={}: {} (media={})",
            message.id,
            message.sender.name,
            message.text,
            message.media.len()
        ),
        LiveEvent::Edited {
            chat_id,
            topic_id,
            message_id,
            text,
            ..
        } => println!(
            "[edited] chat={chat_id} topic={topic_id:?} id={message_id} text={text:?}"
        ),
        LiveEvent::Row { chat_id } => println!("[row] chat={chat_id}"),
        LiveEvent::TopicRows { chat_id, topic_ids } => {
            println!("[row] chat={chat_id} topics={topic_ids:?}");
        }
        LiveEvent::Topic { chat_id, topic_id } => {
            println!("[topic] chat={chat_id} topic={topic_id}");
        }
        LiveEvent::TopicGone { chat_id, topic_id } => {
            println!("[topic gone] chat={chat_id} topic={topic_id}");
        }
        LiveEvent::Rules { chat_id } => println!("[rules] chat={chat_id}"),
        // Not its words: they are private.
        LiveEvent::Note { user_id, .. } => println!("[note] on={user_id}"),
        LiveEvent::There { chat_id } => println!("[there] chat={chat_id}"),
        LiveEvent::Deleted {
            chat_id,
            topic_id,
            message_ids,
        } => println!(
            "[deleted] chat={chat_id} topic={topic_id:?} ids={message_ids:?}"
        ),
        LiveEvent::ReactionAdded {
            chat_id,
            topic_id,
            message_id,
            user_id,
            emoji,
            ..
        } => println!(
            "[reaction+] chat={chat_id} topic={topic_id:?} msg={message_id} user={user_id} emoji={emoji}"
        ),
        LiveEvent::ReactionRemoved {
            chat_id,
            topic_id,
            message_id,
            user_id,
            emoji,
            ..
        } => println!(
            "[reaction-] chat={chat_id} topic={topic_id:?} msg={message_id} user={user_id} emoji={emoji}"
        ),
        LiveEvent::Read {
            chat_id,
            topic_id,
            last_read_message_id,
            mention_count,
        } => println!(
            "[read] chat={chat_id} topic={topic_id:?} last_read={last_read_message_id:?} mentions={mention_count}"
        ),
        LiveEvent::Typing {
            chat_id,
            topic_id,
            user_id,
            user_name,
            ..
        } => println!(
            "[typing] chat={chat_id} topic={topic_id:?} user={user_name}({user_id})"
        ),
        LiveEvent::PollVote {
            chat_id,
            message_id,
            answer_id,
            added,
            ..
        } => println!("[vote] chat={chat_id} id={message_id} answer={answer_id} added={added}"),
    }
}
