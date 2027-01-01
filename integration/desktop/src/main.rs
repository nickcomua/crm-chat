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

// `peer-do poll|poll-voters|poll-vote|poll-clean|scheduled|unschedule|has`.
mod join_typing;
mod polls_schedule;
// `peer-do forum-fixture|forum-send|forum-has|comments-fixture|comments-post|comments-has`.
mod threads;

const LOGIN_PROBE: &str = "login-probe";
/// A phone login's step, never a QR login's.
const LOGIN_EMAIL: &str = "Telegram asked for an e-mail during a QR login";
/// Other networks log in on a page in a window; Telegram has no such step.
const LOGIN_WINDOW: &str = "Telegram asked for a login window, which it does not have";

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
        network: crm_chat_telegram::Network::Telegram,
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
        user: "7".to_owned(),
        handle: String::new(),
        reach: crm_chat_telegram::Reach::default(),
        added: 0,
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
        AuthStep::Email { .. } | AuthStep::EmailCode { .. } => return Err(LOGIN_EMAIL.into()),
        AuthStep::Window { .. } | AuthStep::Emoji { .. } | AuthStep::PairCode { .. } => {
            return Err(LOGIN_WINDOW.into())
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
            Ok(AuthStep::Email { .. } | AuthStep::EmailCode { .. }) => {
                return Err(LOGIN_EMAIL.into())
            }
            Ok(AuthStep::Window { .. } | AuthStep::Emoji { .. } | AuthStep::PairCode { .. }) => {
                return Err(LOGIN_WINDOW.into())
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

/// An account id the client takes: letters, digits, `-` and `_`.
fn account_id(id: &str) -> Result<&str, String> {
    let ok = !id.is_empty()
        && id.len() <= 80
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if ok {
        Ok(id)
    } else {
        Err("usage: login <account id> | elsewhere <from> <account id>".into())
    }
}

/// Logs account `slot` in with a phone number and the code Telegram sends,
/// in the TDLib root (`CRM_CHAT_TDLIB_DIR` or the desktop shell's). The
/// desktop tests use `1` and `2`; the network half `a`, `b`, `c`.
async fn login(slot: &str) -> Result<(), String> {
    let slot = account_id(slot)?;
    let (api_id, api_hash) = credentials_from_env()?;
    let root = database_root();
    let client = Client::open(root)?;
    let phone = prompt("Phone number with country code:", false)?;
    let step = client.begin_phone(slot, api_id, &api_hash, &phone).await?;
    let outcome = finish_login(&client, slot, step).await;
    client.close().await;
    outcome
}

/// Answers the code and password Telegram asks for until the account is in.
async fn finish_login(client: &Client, slot: &str, mut step: AuthStep) -> Result<(), String> {
    loop {
        match step {
            AuthStep::Code { .. } => {
                let code = prompt("Code from Telegram:", true)?;
                step = client.submit_code(slot, &code).await?;
            }
            AuthStep::Email { .. } => {
                let address = prompt("E-mail address for Telegram's codes:", false)?;
                step = client.submit_email(slot, &address).await?;
            }
            AuthStep::EmailCode { address, .. } => {
                let code = prompt(&format!("Code Telegram sent to {address}:"), true)?;
                step = client.submit_code(slot, &code).await?;
            }
            AuthStep::Password { .. } => {
                let password = prompt("Two-step verification password:", true)?;
                step = client.submit_password(slot, &password).await?;
            }
            AuthStep::Qr { .. } => return Err("QR login is not used by this command".into()),
            AuthStep::Window { .. } | AuthStep::Emoji { .. } | AuthStep::PairCode { .. } => {
                return Err(LOGIN_WINDOW.into());
            }
            AuthStep::Authorized { .. } => {
                println!("login-test-account: saved account {slot}");
                return Ok(());
            }
        }
    }
}

/// A second session of a logged-in account (the network half's "A
/// elsewhere"): a QR login of account `id`, approved from account `from`
/// in the same TDLib root. No code; the two-step password if the account
/// has one.
async fn elsewhere(from: &str, id: &str) -> Result<(), String> {
    let (from, id) = (account_id(from)?, account_id(id)?);
    let (api_id, api_hash) = credentials_from_env()?;
    let client = Client::open(database_root())?;
    let outcome = async {
        let restored = client
            .restore_accounts(&[from.to_owned()], api_id, &api_hash)
            .await?;
        if restored.is_empty() {
            return Err(format!("account {from} is not logged in"));
        }
        let link = match client.begin_qr(id, api_id, &api_hash).await? {
            AuthStep::Qr { link, .. } => link,
            step => return finish_login(&client, id, step).await,
        };
        client.confirm_qr(from, &link).await?;
        for _ in 0..60 {
            match client.poll(id).await? {
                AuthStep::Qr { .. } => {
                    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                }
                step => return finish_login(&client, id, step).await,
            }
        }
        Err(format!("account {id} was not let in within a minute"))
    }
    .await;
    client.close().await;
    outcome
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
        .ok_or_else(|| format!("TG_USER_NUMERIC_ID_{slot} is unset"))
}

/// The saved account that is integration-test account `slot` (1 or 2).
/// With `TG_USER_NUMERIC_ID_<slot>` set it is the account with that Telegram
/// user id; otherwise every saved account counts as a test account and slot
/// 1 is the first (the one that approves the web login), slot 2 the next.
async fn test_account(
    client: &Client,
    saved: &[crm_chat_telegram::Account],
    slot: u8,
) -> Result<String, String> {
    if let Ok(want) = test_user_id(slot) {
        for account in saved {
            if client.me(&account.id).await.map(|(user, _)| user) == Ok(want) {
                return Ok(account.id.clone());
            }
        }
        return Err(format!(
            "integration-test account {slot} is not among the saved accounts"
        ));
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

/// The group both accounts are in, for steps that need two senders.
const TEST_GROUP: &str = "crm-chat test group";

/// B's chat id for the shared test group.
async fn test_group(pair: &Pair) -> Result<String, String> {
    let find = |account: &str| {
        let account = account.to_owned();
        async move {
            pair.client
                .search_chats(&account, TEST_GROUP)
                .await
                .map(|found| {
                    found
                        .into_iter()
                        .find(|found| {
                            found.row.title == TEST_GROUP
                                && found.row.kind == crm_chat_telegram::ChatKind::Group
                        })
                        .map(|found| found.row.id)
                })
        }
    };
    if let Some(group) = find(&pair.b).await? {
        return Ok(group);
    }
    // A's test group, without B yet: A adds B once (later runs find B in
    // it), so a group has messages from both.
    let a_group = find(&pair.a)
        .await?
        .ok_or_else(|| format!("neither account is in a group named {TEST_GROUP}"))?;
    let (b_user, _) = pair.client.me(&pair.b).await?;
    pair.client.add_member(&pair.a, &a_group, b_user).await?;
    for _ in 0..30 {
        if let Some(group) = find(&pair.b).await? {
            return Ok(group);
        }
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    }
    Err(format!("B was added to {TEST_GROUP} but does not see it"))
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
/// `peer-send <kind> <file> [self-destruct seconds, or - for none] [duration seconds]`.
/// Prints the sent message's id in B's chat (`peer-send: id <id>`), which
/// `peer-do played` takes.
async fn peer_send(
    kind: &str,
    value: &str,
    destruct: Option<&str>,
    duration: Option<&str>,
) -> Result<(), String> {
    let pair = two_accounts().await?;
    let (_, b_chat) = pair_chats(&pair).await?;
    let sending = std::time::Instant::now();
    let sent = if kind == "text" {
        pair.client
            .send_message(&pair.b, &b_chat, value, None)
            .await?
    } else {
        let bytes = std::fs::read(value).map_err(|_| "could not read the media file".to_owned())?;
        let upload: crm_chat_telegram::Upload = serde_json::from_value(serde_json::json!({
            "kind": kind,
            "name": Path::new(value).file_name().and_then(|n| n.to_str()).unwrap_or("file"),
            "data": base64(&bytes),
            "width": 320,
            "height": 320,
            "duration": duration.and_then(|s| s.parse::<i32>().ok()).unwrap_or(3),
            "selfDestruct": destruct
                .filter(|s| !s.is_empty() && *s != "-")
                .map(|s| s.parse::<i32>().unwrap_or(0)),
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
    let queued = sending.elapsed();
    let ids = wait_sent(&pair, &[sent.id], kind).await?;
    if let Some(id) = ids.first() {
        println!("peer-send: id {id}");
    }
    println!(
        "peer-send: pass ({kind}) queued in {} ms, sent in {} ms",
        queued.as_millis(),
        sending.elapsed().as_millis()
    );
    pair.client.close().await;
    Ok(())
}

/// Times a voice message sent over connections that died without a word,
/// as a phone's do when its network changes or a carrier drops them while
/// idle. B sends one voice message, writes `<signals>/ready` and waits for
/// `<signals>/dropped`: meanwhile the caller (in this process's own network
/// namespace) silently drops every connection open by then. Then B sends
/// another. `mode`: `offline` (TDLib's start), `online` (the account set
/// online first), or `network` (offline, and TDLib told the network changed
/// before the second send, as the page does on a phone).
async fn peer_send_stale(file: &str, signals: &Path, mode: &str) -> Result<(), String> {
    let pair = two_accounts().await?;
    let (_, b_chat) = pair_chats(&pair).await?;
    if mode == "online" {
        pair.client.set_online(&pair.b, true).await?;
    }
    let bytes = std::fs::read(file).map_err(|_| "could not read the voice file".to_owned())?;
    let upload = || -> Result<crm_chat_telegram::Upload, String> {
        serde_json::from_value(serde_json::json!({
            "kind": "voice",
            "name": "voice.ogg",
            "data": base64(&bytes),
            "width": 0,
            "height": 0,
            "duration": 10,
        }))
        .map_err(|_| "bad upload".to_owned())
    };
    let sending = std::time::Instant::now();
    let sent = pair.client.send_media(&pair.b, &b_chat, upload()?).await?;
    wait_sent(&pair, &[sent.id], "first voice message").await?;
    println!(
        "peer-send-stale: first sent in {} ms",
        sending.elapsed().as_millis()
    );
    std::fs::write(signals.join("ready"), "").map_err(|_| "could not signal".to_owned())?;
    while !signals.join("dropped").exists() {
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    let sending = std::time::Instant::now();
    if mode == "network" {
        pair.client.network_changed(&pair.b).await?;
    }
    let sent = pair.client.send_media(&pair.b, &b_chat, upload()?).await?;
    wait_sent(&pair, &[sent.id], "second voice message").await?;
    println!(
        "peer-send-stale: pass ({mode}) second sent over dropped connections in {} ms",
        sending.elapsed().as_millis()
    );
    pair.client.close().await;
    Ok(())
}

/// Waits for TDLib's word that Telegram has B's messages: exiting earlier
/// cancels an upload. (A message still uploading is not in the chat's
/// history, so reading history cannot tell.) Resolves to their ids once
/// sent, in the order of `ids`.
async fn wait_sent(pair: &Pair, ids: &[String], what: &str) -> Result<Vec<String>, String> {
    Ok(wait_sent_by(pair, &pair.b, ids, what)
        .await?
        .into_iter()
        .map(|message| message.id)
        .collect())
}

/// `wait_sent` for either account's messages; resolves to the messages as
/// Telegram has them, in the order of `ids`.
async fn wait_sent_by(
    pair: &Pair,
    account: &str,
    ids: &[String],
    what: &str,
) -> Result<Vec<crm_chat_telegram::Message>, String> {
    let mut sent: std::collections::HashMap<String, crm_chat_telegram::Message> =
        std::collections::HashMap::new();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(300);
    while ids.iter().any(|id| !sent.contains_key(id)) {
        if std::time::Instant::now() >= deadline {
            return Err(format!("the {what} did not finish sending in 300 s"));
        }
        for event in pair.client.updates(account, false).await? {
            if let crm_chat_telegram::LiveEvent::Sent {
                old_id, message, ..
            } = event
            {
                if ids.contains(&old_id) {
                    sent.insert(old_id, message);
                }
            }
        }
    }
    Ok(ids.iter().filter_map(|id| sent.remove(id)).collect())
}

/// The newest message in B's chat with A that `pick` accepts, re-read for
/// up to 60 s while B's copy of the database catches up.
async fn find_message(
    pair: &Pair,
    b_chat: &str,
    pick: impl Fn(&crm_chat_telegram::Message) -> bool,
) -> Result<crm_chat_telegram::Message, String> {
    find_in(pair, &pair.b, b_chat, pick).await
}

/// The newest message in `account`'s chat `chat` that `pick` accepts,
/// re-read for up to 60 s while that copy of the database catches up.
async fn find_in(
    pair: &Pair,
    account: &str,
    chat: &str,
    pick: impl Fn(&crm_chat_telegram::Message) -> bool,
) -> Result<crm_chat_telegram::Message, String> {
    let started = std::time::Instant::now();
    loop {
        if let Some(found) = pair
            .client
            .messages(account, chat, None)
            .await?
            .into_iter()
            .rev()
            .find(&pick)
        {
            return Ok(found);
        }
        if started.elapsed() > std::time::Duration::from_secs(60) {
            return Err("the message is not in the peer chat".into());
        }
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    }
}

/// Waits up to 30 s for TDLib to say account `id` is connected and up to
/// date (`Ready`): a database copy starts out of date, and what it says of a
/// chat before then may be old.
async fn wait_up_to_date(client: &Client, id: &str) -> Result<(), String> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        let ready = client.updates(id, true).await?.iter().any(|event| {
            matches!(
                event,
                crm_chat_telegram::LiveEvent::Connection {
                    state: crm_chat_telegram::Connection::Ready
                }
            )
        });
        if ready {
            // A moment for the updates Telegram sent on the way to apply.
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            return Ok(());
        }
        if std::time::Instant::now() >= deadline {
            return Err("Telegram did not bring the account up to date in 30 s".into());
        }
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    }
}

/// A chat's auto-delete timer in seconds as `id`'s TDLib has it (its
/// `message_auto_delete_time`), or None when the chat is in no list.
async fn auto_delete_of(client: &Client, id: &str, chat: &str) -> Result<Option<i32>, String> {
    Ok(client
        .chat_previews(id)
        .await?
        .iter()
        .find(|preview| preview.id == chat)
        .map(|preview| preview.auto_delete))
}

/// What B does to the chat besides sending one message:
/// `peer-do album <file> <file>`, `reply <text>` (to A's newest message),
/// `edit <marker> <text>` and `delete <marker>` (B's newest message with
/// the marker), `react <marker> <emoji>` (A's newest message with the
/// marker), `pack-sticker <pack name>` (a public pack's first sticker),
/// `receipt` (whether A read B's newest message: none, sent or read),
/// `played <id> [wait seconds]` (whether A played B's voice or round video
/// message `id`, as `peer-send` printed it: `listened=true` once A listened
/// to or watched it, waiting up to `wait` seconds for that), `auto-delete
/// [seconds] [wait seconds]` (B's auto-delete timer for the chat, once B is
/// up to date, waiting up to `wait` seconds for it to be `seconds`), `a-chat`
/// (whether A's chat with B is pinned or archived in Telegram),
/// `a-restore [packs]` (A's chat with B in the main list, not pinned, with
/// no auto-delete timer; the sticker packs named not installed),
/// `forward-post <channels>` (a public channel's post from a while back,
/// forwarded to A), `a-save [marker]` (A saves B's newest message, with the
/// marker when given, to Saved Messages), `a-forward <marker>` (A
/// forwards B's newest message with the marker back into the chat with B)
/// and `first-id [max seconds]` (A's chat with B paged back to its start:
/// A's id for its first message). `delete-id <id>` deletes B's message
/// `id` (as `peer-send` printed it) for both; `group-send <text>` (prints
/// `peer-do: group-send id=…`) and `group-delete <marker>` are B's in the
/// shared group "crm-chat test group".
async fn peer_do(action: &str, first: &str, second: &str) -> Result<(), String> {
    let pair = two_accounts().await?;
    let (_, b_chat) = pair_chats(&pair).await?;
    match action {
        "album" => {
            let upload = |path: &str| -> Result<crm_chat_telegram::Upload, String> {
                let bytes =
                    std::fs::read(path).map_err(|_| "could not read the media file".to_owned())?;
                serde_json::from_value(serde_json::json!({
                    "kind": "photo",
                    "name": Path::new(path).file_name().and_then(|n| n.to_str()).unwrap_or("photo.jpg"),
                    "data": base64(&bytes),
                    "width": 800,
                    "height": 600,
                }))
                .map_err(|_| "bad upload".to_owned())
            };
            let sent = pair
                .client
                .send_album(&pair.b, &b_chat, vec![upload(first)?, upload(second)?])
                .await?;
            let ids = sent
                .into_iter()
                .map(|message| message.id)
                .collect::<Vec<_>>();
            wait_sent(&pair, &ids, "album").await?;
        }
        "reply" => {
            let target = find_message(&pair, &b_chat, |message| !message.outgoing).await?;
            let sent = pair
                .client
                .send_message(&pair.b, &b_chat, first, Some(&target.id))
                .await?;
            wait_sent(&pair, &[sent.id], "reply").await?;
        }
        "edit" => {
            let target = find_message(&pair, &b_chat, |message| {
                message.outgoing && message.text.contains(first)
            })
            .await?;
            pair.client
                .edit_message(&pair.b, &b_chat, &target.id, second)
                .await?;
        }
        "delete" => {
            let target = find_message(&pair, &b_chat, |message| {
                message.outgoing && message.text.contains(first)
            })
            .await?;
            pair.client
                .delete_messages(&pair.b, &b_chat, &[target.id], true)
                .await?;
        }
        // B deletes its message `id` (as `peer-send` printed it) for both.
        "delete-id" => {
            pair.client
                .delete_messages(&pair.b, &b_chat, &[first.to_owned()], true)
                .await?;
            println!("peer-do: delete-id done");
        }
        // B in the shared test group: sends a text, or deletes its newest
        // message with the marker.
        "group-send" => {
            let group = test_group(&pair).await?;
            let sent = pair
                .client
                .send_message(&pair.b, &group, first, None)
                .await?;
            let ids = wait_sent(&pair, &[sent.id], "group message").await?;
            println!(
                "peer-do: group-send id={}",
                ids.first().map_or("", String::as_str)
            );
        }
        "group-delete" => {
            let group = test_group(&pair).await?;
            let target = find_in(&pair, &pair.b, &group, |message| {
                message.outgoing && message.text.contains(first)
            })
            .await?;
            pair.client
                .delete_messages(&pair.b, &group, &[target.id], true)
                .await?;
            println!("peer-do: group-delete done");
        }
        "react" => {
            let target = find_message(&pair, &b_chat, |message| {
                !message.outgoing && message.text.contains(first)
            })
            .await?;
            pair.client
                .react(&pair.b, &b_chat, &target.id, second, true)
                .await?;
        }
        "pack-sticker" => {
            let pack = pair.client.sticker_pack_named(&pair.b, first).await?;
            let sticker = pack
                .stickers
                .first()
                .cloned()
                .ok_or("the pack has no stickers")?;
            let sent = pair
                .client
                .send_sticker(&pair.b, &b_chat, sticker, None, &Default::default())
                .await?;
            wait_sent(&pair, &[sent.id], "sticker").await?;
            println!("peer-do: pack {} stickers={}", pack.id, pack.stickers.len());
        }
        "custom-emoji" => {
            // A public channel's post with custom emoji, forwarded to A:
            // forwarding keeps them and needs no Premium. `first` lists the
            // channels to look in (comma separated).
            let has_custom = |message: &crm_chat_telegram::Message| {
                message.entities.iter().any(|entity| {
                    matches!(
                        entity.kind,
                        crm_chat_telegram::EntityKind::CustomEmoji { .. }
                    )
                })
            };
            let mut found = None;
            'channels: for channel in first.split(',').filter(|name| !name.is_empty()) {
                let chats = pair.client.search_chats(&pair.b, channel).await?;
                let Some(chat) = chats.into_iter().find(|chat| chat.global) else {
                    continue;
                };
                let mut before: Option<String> = None;
                for _ in 0..10 {
                    let page = pair
                        .client
                        .messages(&pair.b, &chat.row.id, before.as_deref())
                        .await?;
                    if let Some(message) = page.iter().rev().find(|message| has_custom(message)) {
                        found = Some((chat.row.id.clone(), message.clone()));
                        break 'channels;
                    }
                    let Some(oldest) = page.first() else { break };
                    before = Some(oldest.id.clone());
                }
            }
            let (channel, message) = found.ok_or("no channel post with custom emoji found")?;
            let sent = pair
                .client
                .forward_messages(
                    &pair.b,
                    &channel,
                    std::slice::from_ref(&message.id),
                    &b_chat,
                )
                .await?;
            let ids: Vec<String> = sent.into_iter().map(|message| message.id).collect();
            wait_sent(&pair, &ids, "forward").await?;
            let custom = message
                .entities
                .iter()
                .filter(|entity| {
                    matches!(
                        entity.kind,
                        crm_chat_telegram::EntityKind::CustomEmoji { .. }
                    )
                })
                .count();
            println!("peer-do: custom-emoji forwarded a post with {custom} custom emoji");
        }
        "read" => {
            // B reads what A sent it: A's messages get their double checks.
            let page = pair.client.messages(&pair.b, &b_chat, None).await?;
            let ids: Vec<String> = page
                .iter()
                .filter(|message| !message.outgoing)
                .map(|message| message.id.clone())
                .collect();
            pair.client.mark_read(&pair.b, &b_chat, &ids).await?;
            println!("peer-do: read {} messages", ids.len());
        }
        "forward-post" => {
            // A public channel's post from a while back (about the 20th
            // newest with text), forwarded to A: its "Forwarded from" leads
            // to the channel at that post, which A has to load. `first`
            // lists the channels to look in (comma separated); one B has
            // not joined is taken (Telegram's public search), and the next
            // when it refuses forwards.
            const DEPTH: usize = 20;
            let raw = |id: &str| id.rsplit_once(':').map_or(id, |(_, raw)| raw).to_owned();
            let mut forwarded = None;
            for name in first.split(',').filter(|name| !name.is_empty()) {
                let Ok(chats) = pair.client.search_chats(&pair.b, name).await else {
                    continue;
                };
                let Some(channel) = chats.into_iter().find(|chat| {
                    chat.global && chat.row.kind == crm_chat_telegram::ChatKind::Channel
                }) else {
                    continue;
                };
                let mut posts = Vec::new();
                let mut before: Option<String> = None;
                for _ in 0..5 {
                    let Ok(page) = pair
                        .client
                        .messages(&pair.b, &channel.row.id, before.as_deref())
                        .await
                    else {
                        break;
                    };
                    posts.extend(
                        page.iter()
                            .rev()
                            .filter(|message| !message.text.is_empty())
                            .cloned(),
                    );
                    let Some(oldest) = page.first() else { break };
                    if posts.len() >= DEPTH {
                        break;
                    }
                    before = Some(oldest.id.clone());
                }
                let Some(post) = posts.get(DEPTH - 1).or(posts.last()).cloned() else {
                    continue;
                };
                let Ok(sent) = pair
                    .client
                    .forward_messages(
                        &pair.b,
                        &channel.row.id,
                        std::slice::from_ref(&post.id),
                        &b_chat,
                    )
                    .await
                else {
                    continue;
                };
                let ids: Vec<String> = sent.into_iter().map(|message| message.id).collect();
                wait_sent(&pair, &ids, "forward").await?;
                forwarded = Some((channel.row, post));
                break;
            }
            let (channel, post) = forwarded.ok_or("no public channel post could be forwarded")?;
            // Whether A is in that channel (then it opens as A's own chat).
            let member = pair
                .client
                .chat_previews(&pair.a)
                .await
                .is_ok_and(|rows| rows.iter().any(|row| raw(&row.id) == raw(&channel.id)));
            println!(
                "peer-do: forward-post message={} a-member={member} title={}",
                post.id, channel.title
            );
        }
        "a-save" => {
            // A forwards B's newest message (with the marker `first`, when
            // given) to its own Saved Messages, so Saved Messages has
            // messages saved from B. Prints A's id for B's message.
            let (a_chat, _) = pair_chats(&pair).await?;
            let newest = find_in(&pair, &pair.a, &a_chat, |message| {
                !message.outgoing && message.text.contains(first)
            })
            .await
            .map_err(|_| "A has no such message from B".to_owned())?;
            let saved = pair.client.saved_messages(&pair.a).await?;
            let sent = pair
                .client
                .forward_messages(
                    &pair.a,
                    &a_chat,
                    std::slice::from_ref(&newest.id),
                    &saved.id,
                )
                .await?;
            let ids: Vec<String> = sent.into_iter().map(|message| message.id).collect();
            wait_sent_by(&pair, &pair.a, &ids, "saved copy").await?;
            println!("peer-do: a-save {}", newest.id);
        }
        "a-forward" => {
            // A forwards B's newest message with the marker `first` back
            // into the chat with B. Its origin is B, or a hidden account
            // when B hides their account in forwards (Telegram's privacy
            // setting): prints A's id for the copy and its origin.
            let (a_chat, _) = pair_chats(&pair).await?;
            let original = find_in(&pair, &pair.a, &a_chat, |message| {
                !message.outgoing && message.text.contains(first)
            })
            .await
            .map_err(|_| "A has no such message from B".to_owned())?;
            let sent = pair
                .client
                .forward_messages(
                    &pair.a,
                    &a_chat,
                    std::slice::from_ref(&original.id),
                    &a_chat,
                )
                .await?;
            let ids: Vec<String> = sent.into_iter().map(|message| message.id).collect();
            let copy = wait_sent_by(&pair, &pair.a, &ids, "forward")
                .await?
                .into_iter()
                .next()
                .ok_or("the forward was not sent")?;
            let origin = copy.forward.as_ref().map_or_else(
                || "none".to_owned(),
                |forward| format!("{:?}", forward.origin),
            );
            println!("peer-do: a-forward id={} origin={origin}", copy.id);
        }
        "a-chat" => {
            // How A's chat with B stands in Telegram, as another device of
            // A's sees it: pinned, archived, marked unread by hand.
            let (a_chat, _) = pair_chats(&pair).await?;
            wait_up_to_date(&pair.client, &pair.a).await?;
            let previews = pair.client.chat_previews(&pair.a).await?;
            let row = previews.iter().find(|preview| preview.id == a_chat);
            println!(
                "peer-do: a-chat pinned={} archived={} marked={}",
                row.is_some_and(|row| row.pinned),
                row.is_some_and(|row| row.archived),
                row.is_some_and(|row| row.marked_unread)
            );
        }
        "a-restore" => {
            // Puts A's chat with B back where a run found it: in the main
            // list, not pinned.
            let (a_chat, _) = pair_chats(&pair).await?;
            pair.client.set_archived(&pair.a, &a_chat, false).await?;
            let _ = pair.client.set_pinned(&pair.a, &a_chat, false, false).await;
            // No auto-delete timer (a run that stopped half way may have
            // left one). TDLib skips a timer it thinks is set already, so A
            // is brought up to date first.
            let _ = wait_up_to_date(&pair.client, &pair.a).await;
            let timer = auto_delete_of(&pair.client, &pair.a, &a_chat).await;
            if let Some(seconds) = timer.ok().flatten().filter(|seconds| *seconds != 0) {
                pair.client.set_auto_delete(&pair.a, &a_chat, 0).await?;
                println!("peer-do: a-restore turned off a {seconds} s auto-delete timer");
            }
            // And the test's sticker packs (comma separated), not installed.
            for name in first.split(',').filter(|name| !name.is_empty()) {
                if let Ok(pack) = pair.client.sticker_pack_named(&pair.a, name).await {
                    if pack.installed {
                        pair.client
                            .set_sticker_pack_installed(&pair.a, &pack.id, false)
                            .await?;
                    }
                }
            }
        }
        "played" => {
            // Telegram's `is_listened` (a voice message) or `is_viewed` (a
            // round video message) on B's own message: set once A played it.
            let wait = std::time::Duration::from_secs(second.parse::<u64>().unwrap_or(0));
            let started = std::time::Instant::now();
            loop {
                let message = find_message(&pair, &b_chat, |message| {
                    message.outgoing && message.id == first
                })
                .await?;
                let listened = message.media.as_ref().is_some_and(|media| media.listened);
                if listened || started.elapsed() >= wait {
                    println!("peer-do: played listened={listened}");
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            }
        }
        "auto-delete" => {
            // B's side of the chat's auto-delete timer, which a private
            // chat shares: what A set from the page.
            wait_up_to_date(&pair.client, &pair.b).await?;
            let want = first.parse::<i32>().ok();
            let wait = std::time::Duration::from_secs(second.parse::<u64>().unwrap_or(0));
            let started = std::time::Instant::now();
            loop {
                let seconds = auto_delete_of(&pair.client, &pair.b, &b_chat).await?;
                let settled = seconds.is_some() && (want.is_none() || seconds == want);
                if settled || started.elapsed() >= wait {
                    println!(
                        "peer-do: auto-delete seconds={}",
                        seconds.map_or_else(|| "unknown".to_owned(), |seconds| seconds.to_string())
                    );
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            }
        }
        "b-newest" => {
            // B's newest message from A, as Telegram gives it to B: its kind
            // and, for media, the size and length (a round video message A
            // recorded arrives as a VideoNote).
            let message = find_message(&pair, &b_chat, |message| {
                !message.outgoing
                    && message.id.parse::<i64>().unwrap_or(0) > first.parse::<i64>().unwrap_or(0)
            })
            .await?;
            match message.media.as_ref() {
                Some(media) => println!(
                    "peer-do: b-newest id={} kind={:?} width={} height={} duration={} mime={} size={}",
                    message.id, media.kind, media.width, media.height, media.duration, media.mime, media.size
                ),
                None => println!("peer-do: b-newest id={} kind=Text", message.id),
            }
        }
        "receipt" => {
            wait_up_to_date(&pair.client, &pair.b).await?;
            let previews = pair.client.chat_previews(&pair.b).await?;
            let receipt = previews
                .iter()
                .find(|preview| preview.id == b_chat)
                .map(|preview| serde_json::to_value(preview.receipt).unwrap_or_default())
                .and_then(|value| value.as_str().map(str::to_owned))
                .unwrap_or_else(|| "none".into());
            println!("peer-do: receipt {receipt}");
        }
        "first-id" => {
            // A's chat with B paged back to its start with getChatHistory,
            // as the thread pages on scroll (`messages`, not backfill.rs,
            // which the page's "Go to first message" uses): A's id for the
            // chat's first message, and for the first one the page shows
            // (one with text or media; a service message has neither).
            // `first` bounds the time (900 s by default); a line every ten
            // pages says how far it got.
            let (a_chat, _) = pair_chats(&pair).await?;
            let limit = std::time::Duration::from_secs(first.parse::<u64>().unwrap_or(900));
            let started = std::time::Instant::now();
            let mut before: Option<String> = None;
            let mut oldest: Option<crm_chat_telegram::Message> = None;
            let mut shown: Option<crm_chat_telegram::Message> = None;
            let mut count = 0usize;
            let mut pages = 0usize;
            loop {
                // Telegram may ask to wait (TDLib's 429 comes through as
                // REQUEST_FAILED): a few tries a page, within the time.
                let mut tries = 0;
                let page = loop {
                    match pair
                        .client
                        .messages(&pair.a, &a_chat, before.as_deref())
                        .await
                    {
                        Ok(page) => break page,
                        Err(error) if tries < 5 && started.elapsed() < limit => {
                            tries += 1;
                            let wait = error
                                .strip_prefix("FLOOD_WAIT_")
                                .and_then(|seconds| seconds.parse::<u64>().ok())
                                .unwrap_or(10)
                                .clamp(1, 120)
                                + 1;
                            println!("peer-do: first-id waiting {wait} s ({error})");
                            tokio::time::sleep(std::time::Duration::from_secs(wait)).await;
                        }
                        Err(error) => return Err(error),
                    }
                };
                // Oldest first: the next page is from before its first.
                let Some(next) = page.first().map(|message| message.id.clone()) else {
                    break;
                };
                if before.as_deref() == Some(next.as_str()) {
                    break;
                }
                // Kept copies of deleted messages are this client's, not
                // Telegram's history.
                let live: Vec<_> = page
                    .into_iter()
                    .filter(|message| !message.deleted)
                    .collect();
                count += live.len();
                if let Some(message) = live
                    .iter()
                    .find(|message| !message.text.is_empty() || message.media.is_some())
                {
                    shown = Some(message.clone());
                }
                if let Some(message) = live.into_iter().next() {
                    oldest = Some(message);
                }
                before = Some(next);
                pages += 1;
                if pages.is_multiple_of(10) {
                    println!(
                        "peer-do: first-id paged {count} messages ({pages} pages, {} s)",
                        started.elapsed().as_secs()
                    );
                }
                if started.elapsed() > limit {
                    return Err(format!(
                        "first-id: not at the first message after {} s ({count} messages)",
                        limit.as_secs()
                    ));
                }
            }
            let kind = |message: &crm_chat_telegram::Message| {
                message.media.as_ref().map_or_else(
                    || "text".to_owned(),
                    |media| {
                        serde_json::to_value(media.kind)
                            .ok()
                            .and_then(|kind| kind.as_str().map(str::to_owned))
                            .unwrap_or_else(|| "?".to_owned())
                    },
                )
            };
            let text = shown.as_ref().map_or_else(String::new, |message| {
                if message.text.is_empty() {
                    message
                        .media
                        .as_ref()
                        .map_or_else(String::new, |media| media.caption.clone())
                } else {
                    message.text.clone()
                }
            });
            println!(
                "peer-do: first-id id={} shown={} kind={} date={} messages={count} pages={pages} seconds={} text={}",
                oldest.as_ref().map_or("none", |message| message.id.as_str()),
                shown.as_ref().map_or("none", |message| message.id.as_str()),
                shown.as_ref().map_or_else(|| "none".to_owned(), kind),
                shown.as_ref().map_or(0, |message| message.date),
                started.elapsed().as_secs(),
                serde_json::to_string(&text).unwrap_or_else(|_| "\"\"".to_owned())
            );
        }
        // Polls and scheduled messages (polls_schedule.rs).
        _ if polls_schedule::handles(action) => {
            polls_schedule::peer_do(&pair, &b_chat, action, first, second).await?;
        }
        // Typing status and joining chats (join_typing.rs).
        _ if join_typing::handles(action) => {
            join_typing::peer_do(&pair, &b_chat, action, first, second).await?;
        }
        // Forum topics and comments (threads.rs).
        _ if threads::handles(action) => {
            threads::peer_do(&pair, action, first, second).await?;
        }
        _ => return Err(format!("unknown peer action {action}")),
    }
    // Give TDLib a moment to hand the change to Telegram before exiting.
    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    println!("peer-do: pass ({action})");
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
        let direction = if message.outgoing {
            "outgoing"
        } else {
            "incoming"
        };
        // What A did to it: replied, forwarded, reacted, edited.
        let mut marks = String::new();
        if let Some(reply) = &message.reply {
            marks.push_str(&format!(" [reply-to {}]", reply.text));
        }
        if message.forward.is_some() {
            marks.push_str(" [forwarded]");
        }
        if message.edited {
            marks.push_str(" [edited]");
        }
        if message.media.as_ref().is_some_and(|media| media.listened) {
            marks.push_str(" [listened]");
        }
        // Its formatting, as Telegram has it.
        for entity in &message.entities {
            let kind = serde_json::to_value(&entity.kind)
                .ok()
                .and_then(|kind| kind.get("type").and_then(|t| t.as_str()).map(str::to_owned))
                .unwrap_or_default();
            marks.push_str(&format!(" [{kind}]"));
        }
        for reaction in &message.reactions {
            marks.push_str(&format!(
                " [reaction {} {}]",
                reaction.emoji, reaction.count
            ));
        }
        match &message.media {
            Some(media) => println!(
                "peer-read: {direction} {} {}{marks}",
                serde_json::to_value(media.kind)
                    .unwrap_or_default()
                    .as_str()
                    .unwrap_or("?"),
                media.caption
            ),
            None => println!("peer-read: {direction} text {}{marks}", message.text),
        }
    }
    pair.client.close().await;
    Ok(())
}

fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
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
        "elsewhere" => {
            let from = args.next().unwrap_or_default();
            elsewhere(&from, &args.next().unwrap_or_default()).await
        }
        "history" => history(&args.next().unwrap_or_default()).await,
        "peer" => peer().await,
        "peer-send" => {
            let kind = args.next().unwrap_or_default();
            let value = args.next().unwrap_or_default();
            let destruct = args.next();
            let duration = args.next();
            peer_send(&kind, &value, destruct.as_deref(), duration.as_deref()).await
        }
        "peer-send-stale" => {
            let file = args.next().unwrap_or_default();
            let signals = args.next().unwrap_or_default();
            let mode = args.next().unwrap_or_default();
            peer_send_stale(&file, Path::new(&signals), &mode).await
        }
        "peer-read" => {
            let since = args.next().unwrap_or_default();
            peer_read(&since, &args.next().unwrap_or_default()).await
        }
        "peer-do" => {
            let action = args.next().unwrap_or_default();
            let first = args.next().unwrap_or_default();
            peer_do(&action, &first, &args.next().unwrap_or_default()).await
        }
        _ => Err(
            "usage: shape | credentials | account | approve | login <id> | elsewhere <from> <id> | history [title]".into(),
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
            network: crm_chat_telegram::Network::Telegram,
            chats: Vec::new(),
            user: "7".to_owned(),
            handle: String::new(),
            reach: crm_chat_telegram::Reach::default(),
            added: 0,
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
            network: crm_chat_telegram::Network::Telegram,
            chats: vec![crm_chat_telegram::Chat {
                id: "account-1:7".to_owned(),
                title: "Ada".to_owned(),
                kind: crm_chat_telegram::ChatKind::Dialog,
            }],
            user: "7".to_owned(),
            handle: String::new(),
            reach: crm_chat_telegram::Reach::default(),
            added: 0,
        };
        require_listed_chats(&account).expect("chat list");
    }
}
