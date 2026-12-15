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
