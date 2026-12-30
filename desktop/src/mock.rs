//! The mock network, for the UI half of the scenarios (decision 7 of
//! `docs/plans/network-contract.md`): built only with the `mock-network`
//! feature, so a release build never has it.
//!
//! It registers the mock with the dispatcher (`dispatch.rs`), which answers
//! its commands, starts the mock's control port (`CRM_CHAT_MOCK_PORT`, for
//! the UI half's runner, `integration/ui/`), and adds the test-only
//! commands, allowed at start by `dispatch::allow` (`build.rs` puts them in
//! the app manifest under the same feature).
//!
//! **Its identity.** The page has no "mock" network, so the mock poses as a
//! real one: `CRM_CHAT_MOCK_AS` (a network's lowercase name), Telegram by
//! default, whose page has every feature. It is registered after every real
//! network, and the dispatcher keeps one network per name, the later
//! (`Registry::new`): the mock stands in for the network it poses as, whose
//! contract commands all reach the mock. "The UI half" in
//! `docs/plans/network-contract.md` has the reasons.
//!
//! **No real network.** A test build reaches none, whatever a scenario or a
//! person at the app presses: the real networks are not registered
//! (`dispatch.rs`), a command the mock does not answer is refused
//! (`answer`, from `networks.rs`), Telegram's own client does not open
//! (`telegram_at`, `lib.rs`), nor does a login window (`login_window.rs`).

use crate::dispatch::Make;

/// The test-only commands this module adds.
pub(crate) const TEST_COMMANDS: &[&str] = &[
    "test_shown_notices",
    "test_shown_reminders",
    "test_read_notice",
    "test_unread_notices",
    "test_desktop_notices",
    "test_advance_clock",
];

/// The network the mock poses as: `CRM_CHAT_MOCK_AS`, else Telegram.
fn pose() -> crm_chat_core::Network {
    named("CRM_CHAT_MOCK_AS").unwrap_or(crm_chat_core::Network::Telegram)
}

/// Refuses what needs a real network.
pub(crate) fn no_real_network<T>() -> Result<T, String> {
    Err(format!(
        "This is a test build: it reaches no real network, only the mock's {}.",
        pose().as_str()
    ))
}

/// Answers a network's command that is not the mock's, without the network:
/// none keeps an account here (the page asks every network as it starts),
/// and anything else is refused, the start of a login first of all.
pub(crate) fn answer(command: &str) -> Result<serde_json::Value, String> {
    if command.ends_with("_restore") {
        Ok(serde_json::json!([]))
    } else {
        no_real_network()
    }
}

/// The network an environment variable names.
fn named(variable: &str) -> Option<crm_chat_core::Network> {
    let wanted = std::env::var(variable)
        .ok()
        .filter(|name| !name.is_empty())?;
    let found = crm_chat_core::Network::ALL
        .into_iter()
        .find(|network| network.as_str() == wanted);
    if found.is_none() {
        eprintln!("mock-network: {variable}={wanted} is no network");
    }
    found
}

fn root(data: &std::path::Path) -> std::path::PathBuf {
    std::env::var_os("CRM_CHAT_MOCK_ROOT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| data.join("mock"))
}

/// A second mock, as the network `CRM_CHAT_MOCK_ALSO` names, for what goes
/// from one network to another. Its account is `also`, its world is in
/// `also/` in the first one's, and its control port is the next one.
fn second() -> Option<Make> {
    named("CRM_CHAT_MOCK_ALSO")?;
    Some(|data| {
        let network = named("CRM_CHAT_MOCK_ALSO").unwrap_or(crm_chat_core::Network::WhatsApp);
        let mock =
            crm_chat_mock_network::MockNetwork::beside(root(data).join("also"), network, "also");
        let port = std::env::var("CRM_CHAT_MOCK_PORT")
            .ok()
            .and_then(|port| port.parse::<u16>().ok())
            .map_or(0, |port| port + 1);
        let control = mock.clone();
        tauri::async_runtime::spawn(async move {
            if let Err(error) = control.start_control_on(port).await {
                eprintln!("mock-network: no second control port: {error}");
            }
        });
        std::sync::Arc::new(mock)
    })
}

/// The mock's registration: its world in `CRM_CHAT_MOCK_ROOT`, else
/// `<app data>/mock/`. Its control port starts with it.
pub(crate) fn registration() -> impl Iterator<Item = Make> {
    let first: Make = |data| {
        let mock = crm_chat_mock_network::MockNetwork::posing_as(root(data), pose());
        let control = mock.clone();
        tauri::async_runtime::spawn(async move {
            if let Err(error) = control.start_control().await {
                eprintln!("mock-network: no control port: {error}");
            }
        });
        std::sync::Arc::new(mock)
    };
    std::iter::once(first).chain(second())
}

/// Shows `CRM_CHAT_MOCK_PAGE` (a file of the page's) in place of the page,
/// when set: the UI half's browser shells run the page in the browser, with
/// this app behind it (`integration/ui/bridge.mjs`), so it must not run here
/// too.
pub(crate) fn choose_page(context: &mut tauri::Context) {
    let Some(page) = std::env::var_os("CRM_CHAT_MOCK_PAGE") else {
        return;
    };
    for window in &mut context.config_mut().app.windows {
        window.url = tauri::WebviewUrl::App(page.clone().into());
    }
}

/// A site on disk in place of the one built in.
struct Site(std::path::PathBuf);

impl tauri::Assets<tauri::Wry> for Site {
    fn get(&self, key: &tauri::utils::assets::AssetKey) -> Option<std::borrow::Cow<'_, [u8]>> {
        let path = self.0.join(key.as_ref().trim_start_matches('/'));
        std::fs::read(path).ok().map(std::borrow::Cow::Owned)
    }

    fn iter(&self) -> Box<tauri::utils::assets::AssetsIter<'_>> {
        Box::new(std::iter::empty())
    }

    fn csp_hashes(
        &self,
        _html_path: &tauri::utils::assets::AssetKey,
    ) -> Box<dyn Iterator<Item = tauri::utils::assets::CspHash<'_>> + '_> {
        Box::new(std::iter::empty())
    }
}

/// The app shows the site in the folder `CRM_CHAT_MOCK_SITE` when set: the
/// performance scenarios measure the page that is released, without the
/// inspector, which keeps every past state (`integration/ui/perf.mjs`).
pub(crate) fn choose_site(context: &mut tauri::Context) {
    if let Some(site) = std::env::var_os("CRM_CHAT_MOCK_SITE").filter(|site| !site.is_empty()) {
        drop(context.set_assets(Box::new(Site(site.into()))));
    }
}

/// Runs `CRM_CHAT_MOCK_SCRIPT` (a file) in every page before the page's own
/// scripts, when set: the performance scenarios count and time what the page
/// does from its first moment (`integration/ui/perf.mjs`).
pub(crate) fn first_script() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    let script = std::env::var_os("CRM_CHAT_MOCK_SCRIPT").and_then(|path| {
        std::fs::read_to_string(&path)
            .inspect_err(|error| eprintln!("mock-network: CRM_CHAT_MOCK_SCRIPT: {error}"))
            .ok()
    });
    tauri::plugin::Builder::new("mock-script")
        .js_init_script(script.unwrap_or_default())
        .build()
}

/// What notifications are up (`notifier.rs`), for a test to check without
/// the operating system's.
#[tauri::command]
pub(crate) async fn test_shown_notices() -> crm_chat_network::notices::Shown {
    crate::notifier::shown()
}

/// "Mark as read" on a chat's notification, as Android's push service does it
/// (`push.rs`): the page is not asked, and may not run.
#[tauri::command]
pub(crate) async fn test_read_notice(
    app: tauri::AppHandle,
    account: String,
    chat_id: String,
) -> Result<(), String> {
    use crm_chat_share::{ghost, Hub};
    use tauri::Manager;
    let data = app
        .path()
        .app_data_dir()
        .map_err(|error| error.to_string())?;
    let network = crate::share::Shell(app).network(pose().as_str())?;
    let rules = ghost::Rules::now(&data.join(ghost::FILE));
    let held = |chat: &str| rules.hold(chat);
    let here = crate::notifier::read(network.as_ref(), &account, &chat_id, &held).await?;
    Ok(crate::notifier::keep(&data, &chat_id, here)?)
}

/// What Android's push service would show of a chat now, by its messages'
/// words (`push.rs`, `unread`): it goes by the network's counts.
#[tauri::command]
pub(crate) async fn test_unread_notices(
    app: tauri::AppHandle,
    account: String,
    chat_id: String,
) -> Result<Vec<String>, String> {
    use crm_chat_share::Hub;
    use tauri::Manager;
    let data = app
        .path()
        .app_data_dir()
        .map_err(|error| error.to_string())?;
    crate::notifier::start(&data);
    let network = crate::share::Shell(app).network(pose().as_str())?;
    let unread = crate::notifier::unread_since(network.as_ref(), &account, 0, None).await?;
    let groups = unread.groups.into_iter();
    let chat = groups.filter(|group| group.chat_id == chat_id);
    Ok(chat
        .flat_map(|group| group.notices)
        .map(|notice| notice.text)
        .collect())
}

/// The reminders notified of in this run (`later.rs`).
static REMINDED: std::sync::Mutex<Vec<crm_chat_core::Reminder>> = std::sync::Mutex::new(Vec::new());

pub(crate) fn reminded(reminder: &crm_chat_core::Reminder) {
    REMINDED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .push(reminder.clone());
}

#[tauri::command]
pub(crate) async fn test_shown_reminders() -> Vec<crm_chat_core::Reminder> {
    REMINDED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
}

/// The desktop's notifications of messages (`notifying.rs`).
#[derive(Debug, Clone, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DesktopNotices {
    /// Those up now: the chat, the title and the text.
    up: Vec<(String, String, String)>,
    /// The chats whose notification has a picture.
    pictured: Vec<String>,
    /// The count on the icon.
    waiting: u32,
}

static NOTICES: std::sync::Mutex<DesktopNotices> = std::sync::Mutex::new(DesktopNotices {
    up: Vec::new(),
    pictured: Vec::new(),
    waiting: 0,
});

fn notices<T>(work: impl FnOnce(&mut DesktopNotices) -> T) -> T {
    work(
        &mut NOTICES
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()),
    )
}

#[cfg_attr(not(desktop), allow(dead_code))]
pub(crate) fn notified(chat_id: &str, title: &str, line: &str, picture: Option<&str>) {
    notices(|notices| {
        notices.up.retain(|(chat, ..)| chat != chat_id);
        notices.up.push((chat_id.into(), title.into(), line.into()));
        notices.pictured.retain(|chat| chat != chat_id);
        if picture.and_then(crate::notifying::png).is_some() {
            notices.pictured.push(chat_id.into());
        }
    });
}

/// The app was locked: those up say no more than that something came.
#[cfg_attr(not(desktop), allow(dead_code))]
pub(crate) fn words_hidden() {
    notices(|notices| {
        for (chat, title, text) in &mut notices.up {
            (*title, *text) = crate::app_lock::bare(chat);
        }
        notices.pictured.clear();
    });
}

#[cfg_attr(not(desktop), allow(dead_code))]
pub(crate) fn notice_closed(chat_id: &str) {
    notices(|notices| notices.up.retain(|(chat, ..)| chat != chat_id));
}

#[cfg_attr(not(desktop), allow(dead_code))]
pub(crate) fn waiting_is(count: u32) {
    notices(|notices| notices.waiting = count);
}

#[tauri::command]
pub(crate) async fn test_desktop_notices() -> DesktopNotices {
    notices(|notices| notices.clone())
}

/// How far `later.rs`'s clock is ahead of the real one, in seconds.
pub(crate) static CLOCK_AHEAD: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);

/// Moves the reminders' clock on, for a test that cannot wait an hour.
#[tauri::command]
pub(crate) async fn test_advance_clock(seconds: i64) {
    CLOCK_AHEAD.fetch_add(seconds, std::sync::atomic::Ordering::SeqCst);
    crate::later::CHANGED.notify_one();
    crate::later::SENDS_CHANGED.notify_one();
}

/// The test-only commands' handler.
pub(crate) fn commands() -> crate::networks::Handler {
    Box::new(tauri::generate_handler![
        test_shown_notices,
        test_shown_reminders,
        test_read_notice,
        test_unread_notices,
        test_desktop_notices,
        test_advance_clock
    ])
}

#[cfg(test)]
mod tests {
    use crm_chat_core::Network;

    #[test]
    fn telegrams_own_client_does_not_open() {
        let root = std::env::temp_dir().join(format!("crm-chat-tdlib-{}", std::process::id()));
        assert!(crate::telegram_at(root.clone()).is_err());
        assert!(!root.exists());
    }

    #[test]
    fn a_command_the_mock_does_not_answer_is_refused() {
        for network in Network::ALL {
            let name = network.as_str();
            assert_eq!(
                super::answer(&format!("{name}_restore")),
                Ok(serde_json::json!([]))
            );
            for command in [
                "begin_login",
                "submit",
                "submit_code",
                "clone_login",
                "load_account",
            ] {
                assert!(super::answer(&format!("{name}_{command}")).is_err());
            }
        }
    }
}
