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
//! - `whoami`: checks the saved login against facebook.com.

#[path = "cli/browser.rs"]
mod browser;

use std::path::PathBuf;

use crm_chat_messenger::{BrowserIdentity, CookieJar, Session};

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
    let dir =
        dir.unwrap_or_else(|| data_home().join("crm-chat-dev/messenger").join(&account));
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
        Some("page") => page(&args).await,
        Some("mailbox") => mailbox(&args).await,
        _ => Err("usage: cli [--account NAME] login|whoami …".to_owned()),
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
        let mut identity = BrowserIdentity::default();
        if let Some(agent) = option(&args.command, "--user-agent") {
            identity.user_agent = agent;
            identity.client_hints.clear();
        }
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

/// Development: saves the messages page's HTML to a file.
async fn page(args: &Args) -> Result<(), String> {
    let session = Session::load(&args.dir)
        .map_err(|e| e.to_string())?
        .ok_or("no saved login: run `login` first")?;
    let out = args.command.get(1).ok_or("page FILE")?;
    let http = crm_chat_messenger::meta::http::Http::new(
        session.cookies.clone(),
        session.identity.clone(),
        "https://www.facebook.com/".parse().expect("url"),
    )
    .map_err(|e| e.to_string())?;
    let response = http
        .get(
            "https://www.facebook.com/messages/".parse().expect("url"),
            crm_chat_messenger::meta::http::Fetch::Document,
        )
        .await
        .map_err(|e| e.to_string())?;
    println!("{} {} bytes from {}", response.status, response.body.len(), response.url);
    std::fs::write(out, &response.body).map_err(|e| e.to_string())?;
    Ok(())
}

/// Development: syncs the mailbox and prints its chats, then events.
async fn mailbox(args: &Args) -> Result<(), String> {
    let session = Session::load(&args.dir)
        .map_err(|e| e.to_string())?
        .ok_or("no saved login: run `login` first")?;
    let http = crm_chat_messenger::meta::http::Http::new(
        session.cookies.clone(),
        session.identity.clone(),
        "https://www.facebook.com/".parse().expect("url"),
    )
    .map_err(|e| e.to_string())?;
    let page = crm_chat_messenger::bootstrap::PageConfig::load(&http)
        .await
        .map_err(|e| e.to_string())?;
    println!("page: user {} ({}), ls version {}, region {:?}", page.user_id, page.name, page.ls_version, page.region_hint);
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let device_id = uuid_v4();
    let mailbox = crm_chat_messenger::mailbox::Mailbox::start(&http, &page, &device_id, Default::default(), tx)
        .await
        .map_err(|e| e.to_string())?;
    for chat in mailbox.chats() {
        println!("{} {:?} {:?} unread={} {:?}", chat.id, chat.kind, chat.title, chat.unread, chat.snippet);
    }
    if let Some(chat) = option(&args.command, "--history") {
        let key: i64 = chat.parse().map_err(|_| "--history THREAD_KEY")?;
        let page = mailbox.history(key, None, 20).await.map_err(|e| e.to_string())?;
        for m in &page.messages {
            println!("  {} {} {}: {:?} media={}", m.timestamp_ms, m.id, m.sender_id, m.text, m.media.len());
        }
        println!("  before: {:?}", page.before);
        if let Some(before) = page.before {
            let older = mailbox.history(key, Some(&before), 20).await.map_err(|e| e.to_string())?;
            for m in &older.messages {
                println!("  {} {} {}: {:?} media={}", m.timestamp_ms, m.id, m.sender_id, m.text, m.media.len());
            }
        }
    }
    let wait = option(&args.command, "--watch").and_then(|s| s.parse().ok()).unwrap_or(0u64);
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(wait);
    while let Ok(Some(event)) = tokio::time::timeout_at(deadline, rx.recv()).await {
        println!("event: {}", serde_json::to_string(&event).unwrap_or_default());
    }
    println!("cursors: {:?}", mailbox.cursors());
    mailbox.close();
    Ok(())
}

fn uuid_v4() -> String {
    let bytes: [u8; 16] = std::array::from_fn(|_| rand_byte());
    format!(
        "{:08x}-{:04x}-4{:03x}-{:04x}-{:012x}",
        u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
        u16::from_be_bytes([bytes[4], bytes[5]]),
        u16::from_be_bytes([bytes[6], bytes[7]]) & 0x0fff,
        (u16::from_be_bytes([bytes[8], bytes[9]]) & 0x3fff) | 0x8000,
        u64::from_be_bytes([0, 0, bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15]])
    )
}

fn rand_byte() -> u8 {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u64(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0));
    h.finish() as u8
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
