//! Desktop-path Telegram check and one-time login through TDLib.
//!
//! `account` follows the Tauri commands `telegram_restore`,
//! `telegram_begin_login`, and `telegram_load_account`: it opens a copy of the
//! saved desktop database, restores each logged-in account, reads that chat
//! list, then starts a QR login and approves it from one saved account.
//! `approve` confirms a QR link from `CRM_CHAT_QR_LINK` for the web test.
//! Prints pass lines and TDLib error codes only. Never print secrets,
//! database contents, phone numbers, login links, or user ids.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use crm_chat_telegram::{database_root, AuthStep, Client};

const LOGIN_PROBE: &str = "login-probe";

struct RemovedOnDrop(PathBuf);

impl Drop for RemovedOnDrop {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn credentials_from_env() -> Result<(i32, String), String> {
    let api_id = std::env::var("TG_ID").map_err(|_| "TG_ID is unset".to_owned())?;
    let api_hash = std::env::var("TG_HASH").map_err(|_| "TG_HASH is unset".to_owned())?;
    let api_id = api_id
        .parse::<i32>()
        .map_err(|_| "TG_ID is not a Telegram application id".to_owned())?;
    if api_hash.len() != 32 {
        return Err("TG_HASH is not a Telegram application hash".into());
    }
    Ok((api_id, api_hash))
}

fn prompt(label: &str, hidden: bool) -> Result<String, String> {
    let mut tty = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open("/dev/tty")
        .map_err(|_| "login needs a terminal".to_owned())?;
    writeln!(tty, "{label}").map_err(|_| "could not prompt".to_owned())?;
    if hidden {
        let _ = std::process::Command::new("stty")
            .arg("-echo")
            .spawn()
            .and_then(|mut child| child.wait());
    }
    let mut line = String::new();
    let mut reader =
        std::io::BufReader::new(tty.try_clone().map_err(|_| "could not read".to_owned())?);
    let read = reader.read_line(&mut line);
    if hidden {
        let _ = std::process::Command::new("stty")
            .arg("echo")
            .spawn()
            .and_then(|mut child| child.wait());
        let _ = writeln!(tty);
    }
    read.map_err(|_| "could not read the prompt".to_owned())?;
    Ok(line.trim().to_owned())
}

async fn credentials() -> Result<(), String> {
    let (api_id, api_hash) = credentials_from_env()?;
    crm_chat_telegram::prove_application_credentials(api_id, &api_hash).await?;
    println!("desktop tdlib: pass (application credentials accepted)");
    Ok(())
}

fn needs_accounts(detail: String) -> Result<(), String> {
    Err(format!("NEEDS TEST ACCOUNTS: {detail}"))
}

fn lexical_normal(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// True when either path is the other, or one lies inside the other.
/// `Path::starts_with` alone misses a destination that normalizes back into
/// the saved tree (`tdlib/../tdlib/copy`) and a saved tree that sits inside
/// the directory `remove_dir_all` would delete.
fn copies_into_saved_tree(source: &Path, dest: &Path) -> bool {
    let source = lexical_normal(source);
    let dest = lexical_normal(dest);
    source == dest || dest.starts_with(&source) || source.starts_with(&dest)
}

fn copy_tree(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::create_dir_all(to).map_err(|_| "could not copy the TDLib directory".to_owned())?;
    for entry in
        std::fs::read_dir(from).map_err(|_| "could not read the TDLib directory".to_owned())?
    {
        let entry = entry.map_err(|_| "could not read the TDLib directory".to_owned())?;
        let kind = entry
            .file_type()
            .map_err(|_| "could not read the TDLib directory".to_owned())?;
        let dest = to.join(entry.file_name());
        if kind.is_dir() {
            copy_tree(&entry.path(), &dest)?;
        } else if kind.is_file() {
            std::fs::copy(entry.path(), &dest)
                .map_err(|_| "could not copy the TDLib directory".to_owned())?;
        }
    }
    Ok(())
}

fn child_dirs(root: &Path) -> Result<Vec<String>, String> {
    let mut names = Vec::new();
    for entry in
        std::fs::read_dir(root).map_err(|_| "could not read the TDLib directory".to_owned())?
    {
        let entry = entry.map_err(|_| "could not read the TDLib directory".to_owned())?;
        if !entry
            .file_type()
            .map_err(|_| "could not read the TDLib directory".to_owned())?
            .is_dir()
        {
            continue;
        }
        if let Ok(name) = entry.file_name().into_string() {
            names.push(name);
        }
    }
    names.sort();
    Ok(names)
}

/// Copy the saved desktop database and open the copy. TDLib writes while it
/// reads, and the saved account directories must stay untouched.
fn isolated_database(source: &Path) -> Result<(PathBuf, RemovedOnDrop), String> {
    let dest = std::env::temp_dir().join(format!("crm-chat-tdlib-accounts-{}", std::process::id()));
    if copies_into_saved_tree(source, &dest) {
        return Err("refusing to open the saved TDLib directory".into());
    }
    let _ = std::fs::remove_dir_all(&dest);
    let guard = RemovedOnDrop(dest.clone());
    copy_tree(source, &guard.0)?;
    Ok((dest, guard))
}

fn shape() -> Result<(), String> {
    let account = crm_chat_telegram::Account {
        id: "account-1".to_owned(),
        title: "Telegram account".to_owned(),
        chats: vec![
            crm_chat_telegram::Chat {
                id: "account-1:7".to_owned(),
                title: "Ada".to_owned(),
                kind: crm_chat_telegram::ChatKind::Dialog,
            },
            crm_chat_telegram::Chat {
                id: "account-1:8".to_owned(),
                title: "Team".to_owned(),
                kind: crm_chat_telegram::ChatKind::Group,
            },
            crm_chat_telegram::Chat {
                id: "account-1:9".to_owned(),
                title: "News".to_owned(),
                kind: crm_chat_telegram::ChatKind::Channel,
            },
        ],
    };
    crm_chat_telegram::require_desktop_authorized(&account)?;
    println!("authorized shape: pass");
    Ok(())
}

fn require_listed_chats(account: &crm_chat_telegram::Account) -> Result<(), String> {
    if account.chats.is_empty() {
        return Err("chat list is empty".into());
    }
    crm_chat_telegram::require_desktop_authorized(account)
}

async fn await_chat_list(
    client: &Client,
    mut account: crm_chat_telegram::Account,
) -> Result<crm_chat_telegram::Account, String> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        if !account.chats.is_empty() {
            require_listed_chats(&account)?;
            return Ok(account);
        }
        if std::time::Instant::now() >= deadline {
            return Err("chat list is empty".into());
        }
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        account = client.load_account(&account.id).await?;
    }
}

async fn qr_login(
    client: &Client,
    approver: &str,
    api_id: i32,
    api_hash: &str,
) -> Result<crm_chat_telegram::Account, String> {
    if approver == LOGIN_PROBE {
        return Err("saved account uses the login probe id".into());
    }
    let started = client.begin_qr(LOGIN_PROBE, api_id, api_hash).await?;
    let link = match started {
        AuthStep::Qr { link, .. } => link,
        AuthStep::Authorized { account } => return await_chat_list(client, account).await,
        AuthStep::Password { .. } => {
            return Err("test account is waiting for a 2FA password and none is stored".into());
        }
        AuthStep::Code { .. } => {
            return Err("Telegram asked for a phone code during a QR login".into());
        }
    };
    let confirmed = client.confirm_qr(approver, &link).await;
    drop(link);
    confirmed?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(45);
    loop {
        match client.poll(LOGIN_PROBE).await {
            Ok(AuthStep::Authorized { account }) => return await_chat_list(client, account).await,
            Ok(AuthStep::Password { .. }) => {
                return Err("test account is waiting for a 2FA password and none is stored".into());
            }
            Ok(AuthStep::Code { .. }) => {
                return Err("Telegram asked for a phone code during a QR login".into());
            }
            Ok(AuthStep::Qr { .. }) => {}
            Err(error)
                if error == "Telegram is still starting"
                    || error == "Telegram did not answer in time" => {}
            Err(error) => return Err(error),
        }
        if std::time::Instant::now() >= deadline {
            return Err("Telegram did not finish QR login in time".into());
        }
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    }
}

async fn accounts() -> Result<(), String> {
    let (api_id, api_hash) = credentials_from_env()?;
    let source = database_root();
    if !source.is_dir() {
        return needs_accounts(format!(
            "no TDLib directory at {}. Log in once in the desktop shell. The test reads a copy of that directory and does not read BWS session entries.",
            source.display()
        ));
    }
    let present = child_dirs(&source)?;
    if present.is_empty() {
        return needs_accounts(format!(
            "{} has no logged-in account. Log in once in the desktop shell. The test reads a copy of that directory and does not read BWS session entries.",
            source.display()
        ));
    }
    let (root, _copy) = isolated_database(&source)?;
    let client = Client::open(root)?;
    let saved = client.restore(api_id, &api_hash).await?;
    let restored = saved
        .iter()
        .map(|account| account.id.as_str())
        .collect::<std::collections::HashSet<_>>();
    let missing = present
        .iter()
        .filter(|id| !restored.contains(id.as_str()))
        .cloned()
        .collect::<Vec<_>>();
    if !missing.is_empty() {
        return needs_accounts(format!(
            "not logged in: {}. Log in once in the desktop shell. The test reads a copy of that directory and does not read BWS session entries.",
            missing.join(", ")
        ));
    }
    let mut listed = Vec::new();
    for account in saved {
        listed.push(await_chat_list(&client, account).await?);
    }
    let Some(approver) = listed.first() else {
        return Err("no saved account can approve QR login".into());
    };
    let approver_id = approver.id.clone();
    let chat_count: usize = listed.iter().map(|account| account.chats.len()).sum();
    println!(
        "authenticated: pass (desktop tdlib, accounts={}, authorized)",
        listed.len()
    );
    println!(
        "chat-list: pass (desktop tdlib, accounts={}, chats={})",
        listed.len(),
        chat_count
    );
    let logged_in = qr_login(&client, &approver_id, api_id, &api_hash).await;
    let logged_out = client.logout(LOGIN_PROBE).await;
    let logged_in = logged_in?;
    logged_out?;
    println!(
        "login: pass (desktop tdlib, qr, chats={})",
        logged_in.chats.len()
    );
    Ok(())
}

/// Approves a QR login started elsewhere (the web integration test) from the
/// first saved desktop account. The link comes from `CRM_CHAT_QR_LINK` so it
/// never appears in argv. Prints `approve: pass` once Telegram accepts it.
async fn approve() -> Result<(), String> {
    let link =
        std::env::var("CRM_CHAT_QR_LINK").map_err(|_| "CRM_CHAT_QR_LINK is unset".to_owned())?;
    let (api_id, api_hash) = credentials_from_env()?;
    let source = database_root();
    if !source.is_dir() || child_dirs(&source)?.is_empty() {
        return needs_accounts(format!(
            "{} has no logged-in account. Log in once in the desktop shell.",
            source.display()
        ));
    }
    let (root, _copy) = isolated_database(&source)?;
    let client = Client::open(root)?;
    let saved = client.restore(api_id, &api_hash).await?;
    // Test account 1 approves, so the page is logged in as it.
    let approver = test_account(&client, &saved, 1).await?;
    client.confirm_qr(&approver, &link).await?;
    println!("approve: pass");
    // Close TDLib before the database copy is removed; removing it under a
    // running client made TDLib abort the process.
    client.close().await;
    Ok(())
}

async fn login(slot: &str) -> Result<(), String> {
    if slot != "1" && slot != "2" {
        return Err("usage: login <1|2>".into());
    }
    let (api_id, api_hash) = credentials_from_env()?;
    let root = database_root();
    let client = Client::open(root)?;
    let phone = prompt("Phone number with country code:", false)?;
    let mut step = client.begin_phone(slot, api_id, &api_hash, &phone).await?;
    loop {
        match step {
            AuthStep::Code { .. } => {
                let code = prompt("Code from Telegram:", true)?;
                step = client.submit_code(slot, &code).await?;
            }
            AuthStep::Password { .. } => {
                let password = prompt("Two-step verification password:", true)?;
                step = client.submit_password(slot, &password).await?;
            }
            AuthStep::Qr { .. } => return Err("QR login is not used by this command".into()),
            AuthStep::Authorized { .. } => {
                println!("login-test-account: saved account {slot}");
                return Ok(());
            }
        }
    }
}

/// Pages through whole chat histories with the shared client, newest to
/// oldest, the way the web thread loads them on scroll. Prints per chat the
/// message count, page count, total time and the slowest page. `filter`
/// keeps chats whose title contains it (case-insensitive); empty means all.
/// Reads a copy of the saved accounts, like `account`.
async fn history(filter: &str) -> Result<(), String> {
    let (api_id, api_hash) = credentials_from_env()?;
    let source = database_root();
    if !source.is_dir() || child_dirs(&source)?.is_empty() {
        return needs_accounts(format!(
            "{} has no logged-in account. Log in once in the desktop shell.",
            source.display()
        ));
    }
    let (root, _copy) = isolated_database(&source)?;
    let client = Client::open(root)?;
    let filter = filter.to_lowercase();
    for account in client.restore(api_id, &api_hash).await? {
        let account = await_chat_list(&client, account).await?;
        for chat in &account.chats {
            if !chat.title.to_lowercase().contains(&filter) {
                continue;
            }
            let started = std::time::Instant::now();
            let mut total = 0usize;
            let mut pages = 0usize;
            let mut slowest = std::time::Duration::ZERO;
            let mut before: Option<String> = None;
            loop {
                let page_started = std::time::Instant::now();
                let page = client
                    .messages(&account.id, &chat.id, before.as_deref())
                    .await?;
                slowest = slowest.max(page_started.elapsed());
                let Some(oldest) = page.first() else {
                    break;
                };
                before = Some(oldest.id.clone());
                total += page.len();
                pages += 1;
            }
            println!(
                "history: {} kind={:?} messages={total} pages={pages} total_ms={} slowest_page_ms={}",
                chat.id,
                chat.kind,
                started.elapsed().as_millis(),
                slowest.as_millis()
            );
        }
    }
    Ok(())
}

/// The two saved test accounts, restored from a copy of the saved database:
/// `a` (the first, which also approves the web login, so the web page is
/// logged in as `a`) and `b`, the peer that sends to `a` and reads what `a` sent.
struct Pair {
    client: Client,
    _copy: RemovedOnDrop,
    a: String,
    b: String,
}

/// The Telegram user id of integration-test account `slot` (1 or 2), from
/// the integration scope.
fn test_user_id(slot: u8) -> Result<i64, String> {
    std::env::var(format!("TG_USER_NUMERIC_ID_{slot}"))
        .ok()
        .and_then(|id| id.trim().parse::<i64>().ok())
        .ok_or_else(|| {
            format!("TG_USER_NUMERIC_ID_{slot} is unset")
        })
}

/// The saved account that is integration-test account `slot` (1 or 2).
/// With `TG_USER_NUMERIC_ID_<slot>` set it is the account with that Telegram
/// user id; otherwise every saved account counts as a test account and slot
/// 1 is the first (the one that approves the web login), slot 2 the next.
async fn test_account(client: &Client, saved: &[crm_chat_telegram::Account], slot: u8) -> Result<String, String> {
    if let Ok(want) = test_user_id(slot) {
        for account in saved {
            if client.me(&account.id).await.map(|(user, _)| user) == Ok(want) {
                return Ok(account.id.clone());
            }
        }
        return Err(format!("integration-test account {slot} is not among the saved accounts"));
    }
    saved
        .get(usize::from(slot) - 1)
        .map(|account| account.id.clone())
        .ok_or_else(|| format!("integration-test account {slot} is not saved"))
}

async fn two_accounts() -> Result<Pair, String> {
    let (api_id, api_hash) = credentials_from_env()?;
    let source = database_root();
    if !source.is_dir() || child_dirs(&source)?.len() < 2 {
        return Err(format!(
            "NEEDS TEST ACCOUNTS: {} needs two logged-in test accounts (nix run .#login-test-account -- 1, then 2).",
            source.display()
        ));
    }
    let (root, copy) = isolated_database(&source)?;
    let client = Client::open(root)?;
    let saved = client.restore(api_id, &api_hash).await?;
    let a = test_account(&client, &saved, 1).await?;
    let b = test_account(&client, &saved, 2).await?;
    Ok(Pair {
        client,
        _copy: copy,
        a,
        b,
    })
}

/// The chat between the two accounts: `(a's chat id, b's chat id)`.
async fn pair_chats(pair: &Pair) -> Result<(String, String), String> {
    let (a_user, _) = pair.client.me(&pair.a).await?;
    let (b_user, _) = pair.client.me(&pair.b).await?;
    let a_chat = pair.client.private_chat(&pair.a, b_user).await?;
    let b_chat = pair.client.private_chat(&pair.b, a_user).await?;
    Ok((a_chat, b_chat))
}

/// Prints the title of B's chat in A's chat list, which the web test opens.
/// The title is a test account's name; it goes to the test, not the log.
async fn peer() -> Result<(), String> {
    let pair = two_accounts().await?;
    let (a_chat, _) = pair_chats(&pair).await?;
    let account = await_chat_list(&pair.client, pair.client.load_account(&pair.a).await?).await?;
    let chat = account
        .chats
        .iter()
        .find(|chat| chat.id == a_chat)
        .ok_or("the peer chat is not in the first account's chat list")?;
    println!("peer-chat-title={}", chat.title);
    pair.client.close().await;
    Ok(())
}

/// B sends to A: `peer-send text <message>` or
/// `peer-send <kind> <file> [self-destruct seconds]`.
async fn peer_send(kind: &str, value: &str, destruct: Option<&str>) -> Result<(), String> {
    let pair = two_accounts().await?;
    let (_, b_chat) = pair_chats(&pair).await?;
    let sent = if kind == "text" {
        pair.client.send_message(&pair.b, &b_chat, value).await?
    } else {
        let bytes = std::fs::read(value).map_err(|_| "could not read the media file".to_owned())?;
        let upload: crm_chat_telegram::Upload = serde_json::from_value(serde_json::json!({
            "kind": kind,
            "name": Path::new(value).file_name().and_then(|n| n.to_str()).unwrap_or("file"),
            "data": base64(&bytes),
            "width": 320,
            "height": 320,
            "duration": 3,
            "selfDestruct": destruct.map(|s| s.parse::<i32>().unwrap_or(0)),
            // A rising and falling shape, so the voice note has a waveform.
            "waveform": if kind == "voice" {
                crm_chat_telegram::encode_waveform(
                    &(0..100u32).map(|i| ((i * 37 % 100) as f32 / 100.0 * 31.0) as u8).collect::<Vec<_>>(),
                )
            } else {
                String::new()
            },
        }))
        .map_err(|_| "bad upload".to_owned())?;
        pair.client.send_media(&pair.b, &b_chat, upload).await?
    };
    // Wait for TDLib's word that Telegram has the message: exiting earlier
    // cancels the upload. (A message still uploading is not in the chat's
    // history, so reading history cannot tell.)
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(300);
    'sent: loop {
        if std::time::Instant::now() >= deadline {
            return Err(format!("the {kind} did not finish sending in 300 s"));
        }
        for event in pair.client.updates(&pair.b).await? {
            if let crm_chat_telegram::LiveEvent::Sent { old_id, .. } = event {
                if old_id == sent.id {
                    break 'sent;
                }
            }
        }
    }
    println!("peer-send: pass ({kind})");
    pair.client.close().await;
    Ok(())
}

/// B reads what it got from A since `since` (unix seconds), one line each:
/// `peer-read: <incoming|outgoing> <media kind or text> <caption or text>`.
/// A database copy starts out of date and catches up gradually, so it
/// re-reads until `expect` incoming messages are there (or 90 s pass).
async fn peer_read(since: &str, expect: &str) -> Result<(), String> {
    let since = since.parse::<i32>().unwrap_or(0);
    let expect = expect.parse::<usize>().unwrap_or(1);
    let pair = two_accounts().await?;
    let (_, b_chat) = pair_chats(&pair).await?;
    let started = std::time::Instant::now();
    let mut page = Vec::new();
    while started.elapsed() < std::time::Duration::from_secs(90) {
        page = pair
            .client
            .messages(&pair.b, &b_chat, None)
            .await?
            .into_iter()
            .filter(|message| message.date >= since)
            .collect::<Vec<_>>();
        if page.iter().filter(|message| !message.outgoing).count() >= expect {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    }
    for message in &page {
        let direction = if message.outgoing { "outgoing" } else { "incoming" };
        match &message.media {
            Some(media) => println!(
                "peer-read: {direction} {} {}",
                serde_json::to_value(media.kind).unwrap_or_default().as_str().unwrap_or("?"),
                media.caption
            ),
            None => println!("peer-read: {direction} text {}", message.text),
        }
    }
    pair.client.close().await;
    Ok(())
}

fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for (index, shift) in [18u32, 12, 6, 0].into_iter().enumerate() {
            out.push(if index <= chunk.len() {
                char::from(ALPHABET[((n >> shift) & 63) as usize])
            } else {
                '='
            });
        }
    }
    out
}

#[tokio::main]
async fn main() {
    let mut args = std::env::args().skip(1);
    let command = args.next().unwrap_or_default();
    let result = match command.as_str() {
        "shape" => shape(),
        "credentials" => credentials().await,
        "account" => accounts().await,
        "approve" => approve().await,
        "login" => login(&args.next().unwrap_or_default()).await,
        "history" => history(&args.next().unwrap_or_default()).await,
        "peer" => peer().await,
        "peer-send" => {
            let kind = args.next().unwrap_or_default();
            let value = args.next().unwrap_or_default();
            let destruct = args.next();
            peer_send(&kind, &value, destruct.as_deref()).await
        }
        "peer-read" => {
            let since = args.next().unwrap_or_default();
            peer_read(&since, &args.next().unwrap_or_default()).await
        }
        _ => Err(
            "usage: shape | credentials | account | approve | login <1|2> | history [title]".into(),
        ),
    };
    if let Err(error) = result {
        if error.starts_with("NEEDS TEST ACCOUNTS:") {
            println!("{error}");
            end(2);
        }
        eprintln!("desktop tdlib: {error}");
        end(1);
    }
    end(0);
}

/// Ends the process without running exit handlers. TDLib's scheduler threads
/// outlive its clients and may still be flushing a database when `exit` tears
/// down OpenSSL and SQLite state, which made TDLib abort (SIGABRT) in a
/// fraction of runs. Output is flushed first; database copies are already
/// removed by the commands' own guards.
fn end(code: i32) -> ! {
    let _ = std::io::Write::flush(&mut std::io::stdout());
    let _ = std::io::Write::flush(&mut std::io::stderr());
    // SAFETY: `_exit` takes a plain status code and never returns.
    unsafe { libc::_exit(code) }
}

#[cfg(test)]
mod tests {
    use super::{copies_into_saved_tree, isolated_database, require_listed_chats};
    use std::path::Path;

    #[test]
    fn a_destination_that_normalizes_into_the_saved_tree_is_refused() {
        let source = Path::new("/data/tdlib");
        let dest = Path::new("/data/tdlib/../tdlib/copy");
        assert!(copies_into_saved_tree(source, dest));
        assert!(copies_into_saved_tree(source, source));
    }

    #[test]
    fn a_saved_tree_inside_the_destination_is_refused() {
        let dest = Path::new("/tmp/crm-chat-tdlib-accounts-7");
        let source = Path::new("/tmp/crm-chat-tdlib-accounts-7/saved");
        assert!(copies_into_saved_tree(source, dest));
    }

    #[test]
    fn a_temp_copy_outside_the_saved_tree_is_allowed() {
        let source = Path::new("/home/me/.local/share/app.crmchat.desktop/tdlib");
        let dest = Path::new("/tmp/crm-chat-tdlib-accounts-7");
        assert!(!copies_into_saved_tree(source, dest));
        assert!(!copies_into_saved_tree(
            Path::new("/tmp/crm-chat-tdlib-accounts-7"),
            Path::new("/tmp/crm-chat-tdlib-accounts-70"),
        ));
    }

    #[test]
    fn the_cleanup_guard_removes_a_partial_copy() {
        let root = std::env::temp_dir().join(format!(
            "crm-chat-iso-src-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("acct")).expect("source");
        std::fs::write(root.join("acct").join("db"), b"x").expect("db");
        let (dest, guard) = isolated_database(&root).expect("copy");
        assert!(dest.join("acct").join("db").is_file());
        assert!(root.join("acct").join("db").is_file());
        assert_ne!(dest, root);
        drop(guard);
        assert!(!dest.exists());
        assert!(root.join("acct").join("db").is_file());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn an_empty_chat_list_is_not_a_logged_in_desktop_account() {
        let account = crm_chat_telegram::Account {
            id: "account-1".to_owned(),
            title: "Ada".to_owned(),
            chats: Vec::new(),
        };
        assert_eq!(
            require_listed_chats(&account).expect_err("empty list"),
            "chat list is empty"
        );
    }

    #[test]
    fn a_restored_chat_list_matches_the_desktop_authorized_shape() {
        let account = crm_chat_telegram::Account {
            id: "account-1".to_owned(),
            title: "Ada".to_owned(),
            chats: vec![crm_chat_telegram::Chat {
                id: "account-1:7".to_owned(),
                title: "Ada".to_owned(),
                kind: crm_chat_telegram::ChatKind::Dialog,
            }],
        };
        require_listed_chats(&account).expect("chat list");
    }
}
