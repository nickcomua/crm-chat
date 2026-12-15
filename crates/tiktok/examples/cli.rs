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
//!   import-cookies [file] sign in with the cookies of a browser already
//!                         logged in to TikTok (reads the file, or stdin);
//!                         use this when login asks for an identity check
//!   whoami                the logged-in user, from tiktok.com

use crm_chat_tiktok::{login, web, Error, LoginStep, QrLogin, Session};
use std::io::Read;
use std::path::PathBuf;

fn account_dir(name: &str) -> PathBuf {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").expect("HOME")).join(".local/share"));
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
        .and_then(|p| p.to_str().and_then(|s| s.split("zoneinfo/").nth(1).map(str::to_owned)))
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
                let to = if to.is_empty() { "your email or phone".to_owned() } else { to };
                eprintln!();
                eprintln!("TikTok wants to verify this login (it would send a code to {to}).");
                eprintln!("Its web page runs that check in its own window, which this tool");
                eprintln!("cannot drive, so it stops here instead of retrying (retrying trips");
                eprintln!("TikTok's attempt limit).");
                eprintln!();
                eprintln!("Instead, sign in to TikTok once in a browser (which runs the check");
                eprintln!("normally), export the tiktok.com cookies, and run:");
                eprintln!("    cli {} import-cookies <cookies-file>", std::env::args().nth(1).unwrap_or_else(|| "<account>".into()));
                return Err(Error::Verification("identity check required; use import-cookies".into()));
            }
            LoginStep::Done(me) => {
                let _ = std::fs::remove_file(dir.join("qr.png"));
                println!("Logged in as {} (@{}, id {}).", me.nickname, me.unique_id, me.user_id);
                println!("Session: {}", crm_chat_tiktok::session::path(&dir).display());
                return Ok(());
            }
        }
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        step = login.poll().await?;
    }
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
    println!("Imported {} (@{}, id {}).", me.nickname, me.unique_id, me.user_id);
    println!("Session: {}", crm_chat_tiktok::session::path(&dir).display());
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

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(account), Some(command)) = (args.first(), args.get(1)) else {
        eprintln!("usage: cli <account> <login|import-cookies|whoami> [args]");
        std::process::exit(2);
    };
    let dir = account_dir(account);
    let result = match command.as_str() {
        "login" => login(dir).await,
        "import-cookies" => import_cookies(dir, args.get(2)).await,
        "whoami" => whoami(dir).await,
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
