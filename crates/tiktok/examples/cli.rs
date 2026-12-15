//! Drive a TikTok account from a terminal.
//!
//!     cargo run -p crm-chat-tiktok --example cli -- <account> <command> [args]
//!
//! The account lives in `~/.local/share/crm-chat-dev/tiktok/<account>/`.
//!
//! Commands:
//!   login                 QR login: writes qr.png in the account directory,
//!                         prints the link and the code; scan it with the
//!                         TikTok app and confirm
//!   whoami                the logged-in user, from tiktok.com

use crm_chat_tiktok::{web, Error, LoginStep, QrLogin, Session};
use std::io::Write;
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

fn prompt(text: &str) -> String {
    print!("{text}");
    std::io::stdout().flush().ok();
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).ok();
    line.trim().to_owned()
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
                println!("TikTok wants to verify this login with a code sent to {to}.");
                login.send_code().await?;
                let code = prompt("Code: ");
                login.submit_code(&code).await?;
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

async fn whoami(dir: PathBuf) -> Result<(), Error> {
    let session = Session::load(&dir)?;
    let web = web::Web::new(session.browser.clone(), session.cookies.clone())?;
    let (me, domains) = crm_chat_tiktok::login::whoami(&web).await?;
    println!("{} (@{}, id {})", me.nickname, me.unique_id, me.user_id);
    println!("IM: {} / {}", domains.im_api, domains.im_frontier);
    Ok(())
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(account), Some(command)) = (args.first(), args.get(1)) else {
        eprintln!("usage: cli <account> <login|whoami> [args]");
        std::process::exit(2);
    };
    let dir = account_dir(account);
    let result = match command.as_str() {
        "login" => login(dir).await,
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
