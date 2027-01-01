//! Drive a TikTok account from a terminal.
//!
//!     cargo run -p crm-chat-tiktok --example cli -- <account> <command> [args]
//!
//! The account lives in `~/.local/share/crm-chat-dev/tiktok/<account>/`.
//!
//! Commands:
//!   login                 QR login: writes qr.png in the account directory,
//!                         prints the link; scan it with the TikTok app and
//!                         confirm
//!   login --browser       a Chromium window on tiktok.com/login with its own
//!                         profile (in the account directory); log in there,
//!                         TikTok runs its identity check in the window. The
//!                         session is saved once signed in; close the window
//!                         or press Ctrl-C to finish. `CHROMIUM` picks the
//!                         browser; `--headless` only tests the window.
//!                         Two phases: a plain window (Google sign-in works),
//!                         read headless after you close it.
//!   login --watch         the old mode: the window is followed live over
//!                         DevTools (Google refuses its sign-in there)
//!   import-cookies [file] sign in with the cookies of a browser already
//!                         logged in to TikTok (reads the file, or stdin)
//!   whoami                the logged-in user, from tiktok.com
//!   read-key              add the key that signs messages to the session, from
//!                         the `login --browser` profile; offline
//!
//! Chat commands, in the direct chat with the stored account <peer> only.
//! Messages are named by the number (#n) `history` prints:
//!   history <peer> [n]          the newest n messages (40)
//!   listen <peer> [seconds]     what the push socket reports (60)
//!   send <peer> <text>
//!   reply <peer> <#n> <text>
//!   react <peer> <#n> <name>    an emoji; `none` clears it
//!   read <peer>                 mark read, and show how far each side read
//!   positions <peer>            only show how far each side read
//!   photo <peer> <#n>           save the photo next to the session

mod browser;
mod chat;

use crm_chat_tiktok::web::Browser;
use crm_chat_tiktok::{login, web, Error, Guard, LoginStep, QrLogin, Session};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const CHROMIUM: &str = "/run/current-system/sw/bin/chromium";

fn account_dir(name: &str) -> PathBuf {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").expect("HOME")).join(".local/share")
        });
    base.join("crm-chat-dev/tiktok").join(name)
}

/// The IANA zone name: `TZ`, else where /etc/localtime points.
fn time_zone() -> String {
    if let Ok(tz) = std::env::var("TZ") {
        if !tz.is_empty() {
            return tz.trim_start_matches(':').to_owned();
        }
    }
    std::fs::read_link("/etc/localtime")
        .ok()
        .and_then(|p| {
            p.to_str()
                .and_then(|s| s.split("zoneinfo/").nth(1).map(str::to_owned))
        })
        .unwrap_or_else(|| "UTC".into())
}

async fn login(dir: PathBuf) -> Result<(), Error> {
    let (mut login, mut step) = QrLogin::start(&dir, &time_zone()).await?;
    loop {
        match step {
            LoginStep::Qr { link, png, text } => {
                std::fs::create_dir_all(&dir)?;
                let path = dir.join("qr.png");
                std::fs::write(&path, png)?;
                println!("{text}");
                println!("Scan with the TikTok app (Profile, the scan icon), then confirm.");
                println!("QR image: {}", path.display());
                println!("Link:     {link}");
                println!("Waiting for the scan…");
            }
            LoginStep::Waiting => {}
            LoginStep::Scanned => println!("Scanned; confirm the login in the TikTok app."),
            LoginStep::Verify { to } => {
                let to = if to.is_empty() {
                    "your email or phone".to_owned()
                } else {
                    to
                };
                eprintln!();
                eprintln!("TikTok wants to verify this login (it would send a code to {to}).");
                eprintln!("Its web page runs that check in its own window, which this tool");
                eprintln!("cannot drive, so it stops here instead of retrying (retrying trips");
                eprintln!("TikTok's attempt limit).");
                eprintln!();
                eprintln!("Instead, log in through a browser window, where TikTok runs the check:");
                eprintln!(
                    "    cli {} login --browser",
                    std::env::args()
                        .nth(1)
                        .unwrap_or_else(|| "<account>".into())
                );
                return Err(Error::Verification(
                    "identity check required; use login --browser".into(),
                ));
            }
            LoginStep::Done(me) => {
                let _ = std::fs::remove_file(dir.join("qr.png"));
                println!(
                    "Logged in as {} (@{}, id {}).",
                    me.nickname, me.unique_id, me.user_id
                );
                println!(
                    "Session: {}",
                    crm_chat_tiktok::session::path(&dir).display()
                );
                return Ok(());
            }
        }
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        step = login.poll().await?;
    }
}

/// The session's browser: ours, with the window's user agent, client hints
/// and language.
fn browser_identity(identity: &browser::Identity) -> Browser {
    let mut b = Browser::new(&time_zone());
    if !identity.user_agent.is_empty() {
        b.user_agent = identity.user_agent.clone();
    }
    b.client_hints = identity.client_hints.clone();
    b.accept_language = identity.accept_language.clone();
    b
}

/// Two-phase login: a plain Chromium window with nothing attached (so
/// "Continue with Google" works), then the same profile reopened headless
/// to read the session, which is saved if TikTok signed the owner in.
async fn browser_login(dir: &Path, headless: bool) -> Result<(), Error> {
    let chromium = std::env::var("CHROMIUM").unwrap_or_else(|_| CHROMIUM.to_owned());
    let profile = browser::profile_dir(dir);
    println!("A Chromium window is open on tiktok.com/login. Log in there any way");
    println!("(Continue with Google works); TikTok may ask you to verify it is you.");
    println!("When you are logged in, CLOSE THE WINDOW; the session is read after that.");
    browser::run_plain(
        &chromium,
        &profile,
        "https://www.tiktok.com/login",
        headless,
    )
    .await
    .map_err(Error::Protocol)?;
    println!("Window closed; reading the session.");
    let mut window = browser::Window::open(&chromium, &profile, "about:blank", true)
        .await
        .map_err(Error::Protocol)?;
    let read = window.read_profile().await;
    let identity = window.identity.clone();
    window.close().await;
    browser::wait_released(&profile)
        .await
        .map_err(Error::Protocol)?;
    let jar = read.map_err(Error::Protocol)?;
    println!("User agent: {}", identity.user_agent);
    for (name, value) in &identity.client_hints {
        println!("{name}: {value}");
    }
    let me = login::import_browser(dir, browser_identity(&identity), jar).await?;
    if let Err(e) = read_key(dir).await {
        println!("No signing key ({e}); TikTok may refuse messages from this session.");
    }
    println!(
        "Logged in as {} (@{}, id {}); session saved.",
        me.nickname, me.unique_id, me.user_id
    );
    println!("Session: {}", crm_chat_tiktok::session::path(dir).display());
    Ok(())
}

/// Follows a visible window over DevTools and saves the session once TikTok
/// has signed the owner in; finishes when the window closes or on Ctrl-C.
/// Google refuses its sign-in in this mode.
async fn watch_login(dir: &Path, headless: bool) -> Result<(), Error> {
    let chromium = std::env::var("CHROMIUM").unwrap_or_else(|_| CHROMIUM.to_owned());
    let mut window = browser::Window::open(
        &chromium,
        &browser::profile_dir(dir),
        "https://www.tiktok.com/login",
        headless,
    )
    .await
    .map_err(Error::Protocol)?;
    println!("A Chromium window is open on tiktok.com/login. Log in there; TikTok may ask");
    println!("you to verify it is you in that window. When you are logged in, close the");
    println!("window or press Ctrl-C here.");
    // The sessionid last saved, and when a save was last tried for which one.
    let mut saved: Option<String> = None;
    let mut tried: Option<(String, Instant)> = None;
    let mut last = web::Jar::default();
    let ended_by = loop {
        match window.tick().await {
            browser::Tick::Cookies(jar) => {
                last = jar.clone();
                let Some(sid) = jar.get("sessionid").map(str::to_owned) else {
                    continue;
                };
                let recent = tried
                    .as_ref()
                    .is_some_and(|(s, at)| *s == sid && at.elapsed() < Duration::from_secs(15));
                if saved.as_deref() == Some(sid.as_str()) || recent {
                    continue;
                }
                tried = Some((sid.clone(), Instant::now()));
                match login::import_browser(dir, browser_identity(&window.identity), jar).await {
                    Ok(me) => {
                        saved = Some(sid);
                        println!(
                            "Logged in as {} (@{}, id {}); session saved.",
                            me.nickname, me.unique_id, me.user_id
                        );
                        println!("Close the window or press Ctrl-C to finish.");
                    }
                    Err(e) => println!("Not signed in yet ({e}); waiting."),
                }
            }
            browser::Tick::Closed => break "closed",
            browser::Tick::Interrupted => break "interrupted",
        }
    };
    window.close().await;
    let Some(sid) = saved else {
        eprintln!(
            "The window was {ended_by} before TikTok signed you in ({} tiktok.com cookies, no session); nothing was saved.",
            last.len()
        );
        return Err(Error::NoSession);
    };
    // Save the newest cookies too, if they still belong to that login.
    if last.get("sessionid") == Some(sid.as_str()) {
        if let Ok(mut session) = Session::load(dir) {
            session.cookies = last;
            session.save(dir)?;
        }
    }
    println!("Session: {}", crm_chat_tiktok::session::path(dir).display());
    Ok(())
}

/// Adds the key the login window signs messages with to the saved session.
/// Reads a copy of the window's storage, offline.
async fn read_key(dir: &Path) -> Result<(), Error> {
    let chromium = std::env::var("CHROMIUM").unwrap_or_else(|_| CHROMIUM.to_owned());
    let stored = browser::read_stored(
        &chromium,
        &browser::profile_dir(dir),
        &[Guard::KEYS, Guard::TICKET],
    )
    .await
    .map_err(Error::Protocol)?;
    let [Some(keys), Some(ticket)] = stored.as_slice() else {
        return Err(Error::NotFound(
            "the signing key in the login window's storage".into(),
        ));
    };
    let mut session = Session::load(dir)?;
    session.guard = Some(Guard::from_storage(keys, ticket)?);
    session.save(dir)?;
    println!("Signing key saved with the session.");
    Ok(())
}

async fn import_cookies(dir: PathBuf, file: Option<&String>) -> Result<(), Error> {
    let cookies = match file {
        Some(path) => std::fs::read_to_string(path)?,
        None => {
            eprintln!("Paste the tiktok.com cookies, then Ctrl-D:");
            let mut buf = String::new();
            std::io::stdin().read_to_string(&mut buf)?;
            buf
        }
    };
    let me = login::import_cookies(&dir, &time_zone(), &cookies).await?;
    println!(
        "Imported {} (@{}, id {}).",
        me.nickname, me.unique_id, me.user_id
    );
    println!(
        "Session: {}",
        crm_chat_tiktok::session::path(&dir).display()
    );
    Ok(())
}

async fn whoami(dir: PathBuf) -> Result<(), Error> {
    let session = Session::load(&dir)?;
    let web = web::Web::new(session.browser.clone(), session.cookies.clone())?;
    let (me, domains) = login::whoami(&web).await?;
    println!("{} (@{}, id {})", me.nickname, me.unique_id, me.user_id);
    println!("IM: {} / {}", domains.im_api, domains.im_frontier);
    Ok(())
}

async fn chat_command(dir: &Path, command: &str, args: &[String]) -> Result<(), Error> {
    let missing = |what: &str| Error::NotFound(format!("{command} needs {what}"));
    let peer = account_dir(args.first().ok_or_else(|| missing("the peer account"))?);
    let number = || {
        args.get(1)
            .and_then(|n| n.trim_start_matches('#').parse::<i64>().ok())
    };
    let index = || number().ok_or_else(|| missing("a message position"));
    let text = |at: usize| {
        args.get(at)
            .filter(|t| !t.is_empty())
            .ok_or_else(|| missing("a text"))
    };
    match command {
        "history" => chat::history(dir, &peer, number().map_or(40, |n| n.max(1) as usize)).await,
        "listen" => chat::listen(dir, &peer, number().map_or(60, |n| n.max(1) as u64)).await,
        "send" => chat::send(dir, &peer, text(1)?).await,
        "reply" => chat::reply(dir, &peer, index()?, text(2)?).await,
        "react" => chat::react(dir, &peer, index()?, text(2)?).await,
        "read" => chat::read(dir, &peer, true).await,
        "positions" => chat::read(dir, &peer, false).await,
        "photo" => chat::photo(dir, &peer, index()?).await,
        other => Err(Error::Unsupported(other.to_owned())),
    }
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(account), Some(command)) = (args.first(), args.get(1)) else {
        eprintln!("usage: cli <account> <login [--browser]|import-cookies [file]|whoami|read-key|history <peer> [n]|listen|send|reply|react|read|positions|photo …>");
        std::process::exit(2);
    };
    let dir = account_dir(account);
    let result = match command.as_str() {
        "login" if args.iter().any(|a| a == "--watch") => {
            watch_login(&dir, args.iter().any(|a| a == "--headless")).await
        }
        "login" if args.iter().any(|a| a == "--browser") => {
            browser_login(&dir, args.iter().any(|a| a == "--headless")).await
        }
        "login" => login(dir).await,
        "import-cookies" => import_cookies(dir, args.get(2)).await,
        "whoami" => whoami(dir).await,
        "read-key" => read_key(&dir).await,
        "history" | "listen" | "send" | "reply" | "react" | "read" | "positions" | "photo" => {
            chat_command(&dir, command, &args[2..]).await
        }
        other => {
            eprintln!("unknown command {other}");
            std::process::exit(2);
        }
    };
    if let Err(e) = result {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}
