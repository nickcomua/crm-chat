//! Drives an Instagram account from a terminal.
//!
//! ```text
//! cargo run -p crm-chat-instagram --example cli -- [--account NAME] <command>
//!
//!   login [--browser PATH]          log in in a Chromium window, keep its cookies
//!   login --cookies FILE [--user-agent UA]
//!                                   import a browser's cookie export
//!   whoami                          load the inbox page, say who is logged in
//!   bio                             read the account's own bio, say how long it is
//! ```
//!
//! Each account lives in `~/.local/share/crm-chat-dev/instagram/<NAME>/`
//! (`NAME` defaults to `default`): `session.json` holds the cookies and the
//! browser's identity; `browser/` is the login window's profile.

#[path = "cli/browser.rs"]
mod browser;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crm_chat_instagram::{BrowserIdentity, Client, CookieJar, Session, Upload};

const USAGE: &str = "usage: cli [--account NAME] login [--browser PATH]\n\
                     \x20      cli [--account NAME] login --cookies FILE [--user-agent UA]\n\
                     \x20      cli [--account NAME] whoami";

fn data_home() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").expect("HOME is set")).join(".local/share")
        })
}

struct Args {
    account: String,
    command: String,
    rest: Vec<String>,
}

impl Args {
    fn parse() -> Option<Self> {
        let mut raw: Vec<String> = std::env::args().skip(1).collect();
        let mut account = "default".to_owned();
        if raw.first().map(String::as_str) == Some("--account") {
            account = raw.get(1)?.clone();
            raw.drain(..2);
        }
        if raw.is_empty() {
            return None;
        }
        let command = raw.remove(0);
        Some(Self {
            account,
            command,
            rest: raw,
        })
    }

    fn flag(&self, name: &str) -> Option<&str> {
        self.rest
            .iter()
            .position(|a| a == name)
            .and_then(|i| self.rest.get(i + 1))
            .map(String::as_str)
    }
}

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[tokio::main]
async fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "crm_chat_instagram=info".into()),
        )
        .with_writer(std::io::stderr)
        .init();
    let Some(args) = Args::parse() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let dir = data_home()
        .join("crm-chat-dev")
        .join("instagram")
        .join(&args.account);
    let result = match args.command.as_str() {
        "login" => login(&args, &dir).await,
        "whoami" => whoami(&dir).await,
        "bio" => bio(&dir).await,
        "page" => page(&args, &dir).await,
        "raw" => raw(&args, &dir).await,
        "chats" => chats(&args, &dir).await,
        "history" => history(&args, &dir).await,
        "send" => send(&args, &dir).await,
        "sendfile" => sendfile(&args, &dir).await,
        "download" => download(&args, &dir).await,
        "watch" => watch(&args, &dir).await,
        "react" => react(&args, &dir).await,
        "read" => read(&args, &dir).await,
        "act" => act(&args, &dir).await,
        "requests" => requests(&dir).await,
        "people" => people(&args, &dir).await,
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

async fn login(args: &Args, dir: &Path) -> Result<()> {
    let session = if let Some(file) = args.flag("--cookies") {
        let cookies = CookieJar::import(&std::fs::read_to_string(file)?, ".instagram.com")?;
        let identity = args
            .flag("--user-agent")
            .map(BrowserIdentity::from_user_agent)
            .unwrap_or_default();
        Session::from_cookies(cookies, identity)?
    } else {
        let chromium = args.flag("--browser").unwrap_or("chromium");
        let profile = browser::profile_dir(dir);
        println!(
            "A Chromium window opens on Instagram's login page (profile {}).\n\
             Log in to the throwaway account and complete any check Instagram asks for.\n\
             The session is saved as soon as you are in; then close the window (or press Ctrl-C).",
            profile.display()
        );
        let login = browser::login(
            chromium,
            &profile,
            "https://www.instagram.com/accounts/login/?next=%2Fdirect%2Finbox%2F",
            |cookies, identity| match Session::from_cookies(cookies.clone(), identity.clone())
                .and_then(|session| session.save(dir).map(|()| session))
            {
                Ok(session) => println!(
                    "logged in as Instagram user {}; session saved in {}",
                    session.user_id,
                    dir.display()
                ),
                Err(error) => eprintln!("could not save the session: {error}"),
            },
        )
        .await?;
        println!(
            "browser: {}\n  hints: {}",
            login.identity.user_agent,
            login
                .identity
                .client_hints
                .iter()
                .map(|(k, v)| format!("{k}: {v}"))
                .collect::<Vec<_>>()
                .join("\n         ")
        );
        Session::from_cookies(login.cookies, login.identity)?
    };
    let client = Client::login(dir, session)?;
    let viewer = client.connect().await?;
    println!(
        "Instagram user {} @{} is logged in; session in {}",
        viewer.user_id,
        viewer.username,
        client.dir().display()
    );
    Ok(())
}

/// `page PATH OUT`: loads an instagram.com page as the client does and
/// writes the HTML to OUT, for debugging the page scraper.
async fn page(args: &Args, dir: &Path) -> Result<()> {
    let (Some(path), Some(out)) = (args.rest.first(), args.rest.get(1)) else {
        return Err("usage: page PATH OUT".into());
    };
    let client = Client::open(dir)?;
    let url = url::Url::parse(crm_chat_instagram::ORIGIN)?.join(path)?;
    let reply = client
        .http()
        .get(url, crm_chat_instagram::meta::http::Fetch::Document)
        .await?;
    std::fs::write(out, &reply.body)?;
    println!(
        "{} {} ({} bytes)",
        reply.status,
        reply.url,
        reply.body.len()
    );
    for (name, value) in &reply.headers {
        if name == "set-cookie" {
            let text = value.to_str().unwrap_or_default();
            println!("set-cookie: {}", text.split('=').next().unwrap_or_default());
        }
    }
    Ok(())
}

/// `raw NAME VARIABLES OUT`: runs one of `api`'s operations by its name
/// with VARIABLES (JSON) and writes its `data` to OUT, for reading the
/// shapes Instagram answers with.
async fn raw(args: &Args, dir: &Path) -> Result<()> {
    let (Some(name), Some(variables), Some(out)) =
        (args.rest.first(), args.rest.get(1), args.rest.get(2))
    else {
        return Err("usage: raw NAME VARIABLES OUT".into());
    };
    use crm_chat_instagram::api;
    let operation = [
        api::INBOX,
        api::INBOX_PAGE,
        api::THREAD,
        api::MESSAGES,
        api::DELTAS,
        api::TOPSEARCH,
        api::HOVER_CARD,
        api::FOLLOW_REQUESTS,
        api::STORY_TRAY,
        api::STORIES,
        api::PROFILE_POSTS,
    ]
    .into_iter()
    .find(|o| o.name == name)
    .ok_or("not a read-only operation of api.rs")?;
    let client = Client::open(dir)?;
    let viewer = client.connect().await?;
    let variables: serde_json::Value = serde_json::from_str(
        &variables
            .replace("$IGID", &viewer.igid)
            .replace("$DEVICE", &uuid_like()),
    )?;
    let data = client.graphql_raw(operation, &variables).await?;
    std::fs::write(out, serde_json::to_vec_pretty(&data)?)?;
    println!("{name}: wrote {out}");
    Ok(())
}

fn uuid_like() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    format!("{nanos:032x}")
}

/// Opens the account, loads the inbox page and the first chat page.
async fn connected(dir: &Path) -> Result<(Client, crm_chat_instagram::model::ChatPage)> {
    let client = Client::open(dir)?;
    client.connect().await?;
    let page = client.chats(None, 20).await?;
    Ok((client, page))
}

/// `chats [--more]`: the newest chats (and the next page with `--more`).
async fn chats(args: &Args, dir: &Path) -> Result<()> {
    let (client, mut page) = connected(dir).await?;
    loop {
        for chat in &page.chats {
            println!(
                "{}\t{:?}\t{}\t{}{}\t{}",
                chat.id,
                chat.kind,
                chat.title,
                if chat.unread { "unread " } else { "" },
                chat.date,
                chat.text.replace('\n', " ")
            );
        }
        match (&page.cursor, args.rest.iter().any(|a| a == "--more")) {
            (Some(cursor), true) => page = client.chats(Some(cursor), 20).await?,
            _ => break,
        }
    }
    Ok(())
}

fn print_message(m: &crm_chat_instagram::model::Message) {
    let mut line = format!(
        "{}\t{}\t{}\t{}",
        m.id,
        m.date,
        if m.outgoing { "out" } else { "in " },
        m.text.replace('\n', " ")
    );
    for media in &m.media {
        line += &format!(
            " [{:?} {}x{} {}s {}]",
            media.kind,
            media.width,
            media.height,
            media.duration,
            media.url.split('?').next().unwrap_or_default()
        );
    }
    if let Some(share) = &m.share {
        line += &format!(
            " [card {} by {:?} {}x{}]",
            share.url, share.title, share.width, share.height
        );
    }
    if let Some(reply) = &m.reply {
        line += &format!(" (reply to {}: {})", reply.message_id, reply.text);
    }
    for r in &m.reactions {
        line += &format!(
            " {{{} x{}{}}}",
            r.emoji,
            r.count,
            if r.chosen { " mine" } else { "" }
        );
    }
    println!("{line}");
}

/// `history CHAT [PAGES]`: a chat's newest messages, PAGES pages deep.
async fn history(args: &Args, dir: &Path) -> Result<()> {
    let chat = args.rest.first().ok_or("usage: history CHAT [PAGES]")?;
    let pages: u32 = args
        .rest
        .get(1)
        .map(|p| p.parse())
        .transpose()?
        .unwrap_or(1);
    let (client, _) = connected(dir).await?;
    let mut cursor = None;
    for _ in 0..pages {
        let page = client.history(chat, cursor.as_deref(), 20).await?;
        page.messages.iter().for_each(print_message);
        cursor = page.cursor;
        if cursor.is_none() {
            break;
        }
        println!("-- more");
    }
    Ok(())
}

/// `send CHAT TEXT [--reply MESSAGE]`.
async fn send(args: &Args, dir: &Path) -> Result<()> {
    let (Some(chat), Some(text)) = (args.rest.first(), args.rest.get(1)) else {
        return Err("usage: send CHAT TEXT [--reply MESSAGE]".into());
    };
    let (client, _) = connected(dir).await?;
    let id = client.send_text(chat, text, args.flag("--reply")).await?;
    println!("sent {id}");
    Ok(())
}

/// `sendfile CHAT PATH [--voice] [--reply MESSAGE]`: sends a photo, video
/// or file, or with `--voice` a voice message.
async fn sendfile(args: &Args, dir: &Path) -> Result<()> {
    let (Some(chat), Some(path)) = (args.rest.first(), args.rest.get(1)) else {
        return Err("usage: sendfile CHAT PATH [--voice] [--reply MESSAGE]".into());
    };
    let path = Path::new(path);
    let data = std::fs::read(path)?;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let mime = match ext.as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "mp4" => "video/mp4",
        "m4a" | "mp4a" => "audio/mp4",
        "ogg" | "oga" | "opus" => "audio/ogg",
        "webm" => "audio/webm",
        "mp3" => "audio/mpeg",
        "pdf" => "application/pdf",
        "txt" => "text/plain",
        _ => "application/octet-stream",
    };
    let upload = if args.rest.iter().any(|a| a == "--voice") {
        Upload::voice(name, mime, data)
    } else {
        Upload::file(name, mime, data)
    };
    let (client, _) = connected(dir).await?;
    let id = client
        .send_media(chat, &upload, args.flag("--reply"))
        .await?;
    println!("sent {id}");
    Ok(())
}

/// `watch [--seconds N] [--raw DIR]`: prints live changes for N seconds
/// (default 120); with `--raw`, writes each raw change to DIR.
async fn watch(args: &Args, dir: &Path) -> Result<()> {
    let seconds: u64 = args
        .flag("--seconds")
        .and_then(|s| s.parse().ok())
        .unwrap_or(120);
    let raw = args.flag("--raw").map(PathBuf::from);
    let (client, _) = connected(dir).await?;
    let mut live = client.live().await?;
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(seconds);
    let mut count = 0;
    loop {
        if let Some(dir) = &raw {
            // Raw changes, for development.
            let next = tokio::time::timeout_at(deadline, live.next()).await;
            let Ok(next) = next else { break };
            let Some(updates) = next? else {
                println!("gateway closed");
                break;
            };
            for update in updates {
                if let crm_chat_instagram::live::Update::Mutation(m) = update {
                    count += 1;
                    println!("{}", m["__typename"].as_str().unwrap_or("?"));
                    std::fs::write(dir.join(format!("mutation-{count}.json")), m.to_string())?;
                } else {
                    println!("{update:?}");
                }
            }
            continue;
        }
        let next = tokio::time::timeout_at(deadline, client.updates(&mut live)).await;
        let Ok(next) = next else { break };
        let Some(events) = next? else {
            println!("gateway closed");
            break;
        };
        for event in events {
            match &event {
                crm_chat_instagram::LiveEvent::Message { message } => {
                    print!("message ");
                    print_message(message);
                }
                other => println!("{other:?}"),
            }
        }
    }
    live.close().await;
    Ok(())
}

/// `download CHAT MESSAGE PATH`: saves a received message's media.
async fn download(args: &Args, dir: &Path) -> Result<()> {
    let (Some(chat), Some(message), Some(path)) =
        (args.rest.first(), args.rest.get(1), args.rest.get(2))
    else {
        return Err("usage: download CHAT MESSAGE PATH".into());
    };
    let (client, _) = connected(dir).await?;
    let page = client.history(chat, None, 40).await?;
    let media = page
        .messages
        .iter()
        .find(|m| &m.id == message)
        .and_then(|m| m.media.first())
        .ok_or("no such message with media in the newest 40")?;
    let data = client.download(&media.url).await?;
    std::fs::write(path, &data)?;
    println!("{:?} {} bytes", media.kind, data.len());
    Ok(())
}

/// `react CHAT MESSAGE [EMOJI]`: sets, or without EMOJI removes, a reaction.
async fn react(args: &Args, dir: &Path) -> Result<()> {
    let (Some(chat), Some(message)) = (args.rest.first(), args.rest.get(1)) else {
        return Err("usage: react CHAT MESSAGE [EMOJI]".into());
    };
    let (client, _) = connected(dir).await?;
    client
        .react(chat, message, args.rest.get(2).map(String::as_str))
        .await?;
    println!("ok");
    Ok(())
}

/// `read CHAT MESSAGE`: marks the chat read up to MESSAGE.
async fn read(args: &Args, dir: &Path) -> Result<()> {
    let (Some(chat), Some(message)) = (args.rest.first(), args.rest.get(1)) else {
        return Err("usage: read CHAT MESSAGE".into());
    };
    let (client, _) = connected(dir).await?;
    client.history(chat, None, 1).await?;
    client.mark_read(chat, message).await?;
    println!("ok");
    Ok(())
}

/// `act CHAT mute|unmute|pin|unpin|unread|unmark|hide|edit MESSAGE TEXT|unsend
/// MESSAGE`: one of the inbox's chat actions, then the chat's row as
/// Instagram has it.
async fn act(args: &Args, dir: &Path) -> Result<()> {
    let (Some(chat), Some(action)) = (args.rest.first(), args.rest.get(1)) else {
        return Err("usage: act CHAT ACTION [MESSAGE [TEXT]]".into());
    };
    let (client, _) = connected(dir).await?;
    let message = || args.rest.get(2).map(String::as_str).ok_or("which message?");
    match action.as_str() {
        "mute" | "unmute" => client.mute(chat, action == "mute").await?,
        "pin" | "unpin" => client.pin(chat, action == "pin").await?,
        "unread" | "unmark" => client.mark_unread(chat, action == "unread").await?,
        "hide" => client.hide_thread(chat).await?,
        "edit" => {
            let text = args
                .rest
                .get(3)
                .ok_or("usage: act CHAT edit MESSAGE TEXT")?;
            client.edit(chat, message()?, text).await?
        }
        "unsend" => client.unsend(chat, message()?).await?,
        _ => return Err(format!("no action {action}").into()),
    }
    let page = client.chats(None, 20).await?;
    match page.chats.iter().find(|row| &row.id == chat) {
        Some(row) => println!(
            "ok: muted {} pinned {} unread {}",
            row.muted, row.pinned, row.unread
        ),
        None => println!("ok: not among the newest chats"),
    }
    Ok(())
}

/// `people search QUERY|card USER|follow USER|unfollow USER|asking|tray|stories
/// USER|posts USERNAME`: people, stories and posts, counted rather than
/// shown (no names). Nothing here marks a story seen.
async fn people(args: &Args, dir: &Path) -> Result<()> {
    use crm_chat_instagram::people::Relate;
    let what = args.rest.first().map(String::as_str).unwrap_or_default();
    let arg = args.rest.get(1).map(String::as_str).unwrap_or_default();
    let client = Client::open(dir)?;
    client.connect().await?;
    let state = |user: crm_chat_instagram::api::IgUser| {
        let f = user.friendship_status.unwrap_or_default();
        format!(
            "following {} asked {} asks {} private {}",
            f.following,
            f.outgoing_request,
            f.incoming_request,
            user.is_private.unwrap_or(false)
        )
    };
    match what {
        "search" => {
            let found = client.find_people(arg).await?;
            let exact = found.iter().any(|user| user.username == arg);
            println!("{} found, the username among them: {exact}", found.len());
        }
        "card" => println!("{}", state(client.person(arg).await?)),
        "follow" | "unfollow" => {
            let how = if what == "follow" {
                Relate::Follow
            } else {
                Relate::Unfollow
            };
            client.relate(arg, how).await?;
            println!("{}", state(client.person(arg).await?));
        }
        "asking" => println!("{} asking", client.follow_requests().await?.len()),
        "tray" => println!("{} in the stories tray", client.story_tray().await?.len()),
        "stories" => {
            let stories = client.stories(arg).await?;
            let kinds: Vec<i64> = stories.iter().map(|s| s.media_type).collect();
            println!("{} stories, media types {kinds:?}", stories.len());
        }
        "posts" => {
            let page = client.posts(arg, None).await?;
            println!("{} posts, more: {}", page.posts.len(), page.next.is_some());
        }
        _ => {
            return Err(
                "usage: people search|card|follow|unfollow|asking|tray|stories|posts".into(),
            )
        }
    }
    Ok(())
}

/// `requests`: the message requests waiting, without opening them.
async fn requests(dir: &Path) -> Result<()> {
    let (client, _) = connected(dir).await?;
    let requests = client.message_requests(15).await?;
    println!("{} requests", requests.len());
    Ok(())
}

/// Reads the account's own bio, once: whether Instagram answered, and how
/// long it is.
async fn bio(dir: &Path) -> Result<()> {
    let client = Client::open(dir)?;
    let viewer = client.connect().await?;
    let bio = client.bio(&viewer.user_id).await?;
    println!("a bio of {} characters", bio.chars().count());
    Ok(())
}

async fn whoami(dir: &Path) -> Result<()> {
    let client = Client::open(dir)?;
    let viewer = client.connect().await?;
    println!(
        "Instagram user {} @{} (Direct id {})",
        viewer.user_id, viewer.username, viewer.igid
    );
    Ok(())
}
