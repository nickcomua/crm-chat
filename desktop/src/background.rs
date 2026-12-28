//! The desktop app with its window closed: closing hides the window while a
//! tray icon shows (Open, Quit), and a setting turns that off. Without a
//! tray to come back from, closing quits as it always did. Also "open at
//! login" (off unless chosen).
//!
//! The settings are this shell's own, in `desktop.json` in the app's data
//! directory; the page shows them (`desktop_settings`). Android has neither.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};
use tauri::Manager;

/// The login entry's name, by the app's identifier.
const AUTOSTART: &str = "app.crmchat.desktop.desktop";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct Settings {
    pub close_to_tray: bool,
    pub open_at_login: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            close_to_tray: true,
            open_at_login: false,
        }
    }
}

/// The settings, and whether there is a tray for the first one.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Shown {
    #[serde(flatten)]
    settings: Settings,
    tray: bool,
}

/// A tray shows our icon now.
static TRAY: AtomicBool = AtomicBool::new(false);

pub(crate) fn tray_shows() -> bool {
    TRAY.load(Ordering::SeqCst)
}

fn path(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_data_dir()
        .map(|data| data.join("desktop.json"))
        .map_err(|_| "could not resolve the app's data directory".to_owned())
}

fn read(path: &Path) -> Settings {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn settings(app: &tauri::AppHandle) -> Settings {
    path(app).map(|path| read(&path)).unwrap_or_default()
}

#[tauri::command]
pub(crate) async fn desktop_settings(app: tauri::AppHandle) -> Shown {
    Shown {
        settings: settings(&app),
        tray: tray_shows(),
    }
}

#[tauri::command]
pub(crate) async fn set_desktop_settings(
    app: tauri::AppHandle,
    close_to_tray: bool,
    open_at_login: bool,
) -> Result<Shown, String> {
    let wanted = Settings {
        close_to_tray,
        open_at_login,
    };
    // First what can fail outside: the kept setting then says what is so.
    if settings(&app).open_at_login != open_at_login {
        open_at_login_is(&app, open_at_login)?;
    }
    let path = path(&app)?;
    let failed = |error: std::io::Error| format!("Could not keep the setting: {error}");
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(failed)?;
    }
    let text = serde_json::to_string(&wanted).map_err(|error| error.to_string())?;
    std::fs::write(&path, text).map_err(failed)?;
    Ok(Shown {
        settings: wanted,
        tray: tray_shows(),
    })
}

/// What a keyboard shortcut does to the window (web/src/shortcuts.ts).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum WindowChange {
    Minimise,
    /// As its close button: hidden with a tray, else quit.
    Hide,
    Quit,
}

#[tauri::command]
pub(crate) async fn desktop_window(app: tauri::AppHandle, what: WindowChange) {
    #[cfg(desktop)]
    match what {
        WindowChange::Minimise => {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.minimize();
            }
        }
        WindowChange::Hide => {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.close();
            }
        }
        WindowChange::Quit => quit(&app),
    }
    #[cfg(not(desktop))]
    let _ = (app, what);
}

/// Whether closing the window only hides it.
fn hides(settings: Settings, tray: bool) -> bool {
    settings.close_to_tray && tray
}

/// The main window is asked to close: hidden (`true`), or let go.
#[cfg(desktop)]
pub(crate) fn closing(app: &tauri::AppHandle) -> bool {
    if !hides(settings(app), tray_shows()) {
        return false;
    }
    let Some(window) = app.get_webview_window("main") else {
        return false;
    };
    if window.hide().is_err() {
        return false;
    }
    on_screen(&window, false);
    true
}

/// The main window changed its size or its focus: a minimised one is out of
/// sight too, where the system says so.
#[cfg(desktop)]
pub(crate) fn changed(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let gone = matches!(window.is_visible(), Ok(false));
        let small = matches!(window.is_minimized(), Ok(true));
        crate::discord::set_hidden(gone || small);
    }
}

/// How long quitting waits for the page's videos.
#[cfg(target_os = "linux")]
const LEAVE_WITHIN: std::time::Duration = std::time::Duration::from_secs(2);

/// The main window is on its way out (`leaving`).
#[cfg(target_os = "linux")]
static LEAVING: AtomicBool = AtomicBool::new(false);

/// The main window is let go: out of sight at once (`true`), and closed once
/// the page's videos are. A page that closes while one of them opens never
/// ends: WebKitGTK's web process stands still, and aborts ten seconds later
/// (web/src/mediaOpening.ts).
#[cfg(target_os = "linux")]
pub(crate) fn leaving(app: &tauri::AppHandle) -> bool {
    let Some(window) = app.get_webview_window("main") else {
        return false;
    };
    if window.hide().is_err() {
        return false;
    }
    if !LEAVING.swap(true, Ordering::SeqCst) {
        std::thread::spawn(move || {
            without_media(&window);
            let _ = window.destroy();
        });
    }
    true
}

/// The app is quitting, or its main window is closing for good.
pub(crate) fn is_leaving() -> bool {
    #[cfg(target_os = "linux")]
    return LEAVING.load(Ordering::SeqCst);
    #[cfg(not(target_os = "linux"))]
    false
}

#[cfg(all(desktop, not(target_os = "linux")))]
pub(crate) fn leaving(_app: &tauri::AppHandle) -> bool {
    false
}

/// Quits from the tray, letting go of the videos first as `leaving` does. The
/// main window may be gone already, with a login window still open.
#[cfg(target_os = "linux")]
fn quit(app: &tauri::AppHandle) {
    LEAVING.store(true, Ordering::SeqCst);
    let app = app.clone();
    std::thread::spawn(move || {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.hide();
            without_media(&window);
        }
        app.exit(0);
    });
}

/// Quits; no video needs letting go of outside WebKitGTK.
#[cfg(all(desktop, not(target_os = "linux")))]
fn quit(app: &tauri::AppHandle) {
    app.exit(0);
}

/// How long the app may take to end after a SIGTERM: the videos, what the
/// person has just said (`dispatch::HAND_OVER_WITHIN`), the networks, and
/// TDLib's 3 s (crates/telegram/src/quit.rs).
#[cfg(target_os = "linux")]
const END_WITHIN: std::time::Duration = std::time::Duration::from_secs(13);

/// A SIGTERM (the session ends) quits as the tray does. An app that stands
/// still ends all the same, only later.
#[cfg(target_os = "linux")]
fn quit_when_told(app: &tauri::AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        use tokio::signal::unix::{signal, SignalKind};
        // Without a listener the signal ends the app at once.
        let Ok(mut told) = signal(SignalKind::terminate()) else {
            return;
        };
        if told.recv().await.is_some() {
            quit(&app);
            tokio::time::sleep(END_WITHIN).await;
            std::process::exit(1);
        }
    });
}

/// Has the page let go of its videos, and waits until it has, or a while. A
/// page that gives no answer is not waited for longer.
#[cfg(target_os = "linux")]
fn without_media(window: &tauri::WebviewWindow) {
    let by = std::time::Instant::now() + LEAVE_WITHIN;
    let (tell, told) = std::sync::mpsc::channel();
    while let Some(left) = by.checked_duration_since(std::time::Instant::now()) {
        let tell = tell.clone();
        let asked = window.eval_with_callback("globalThis.crmLetGoOfAll?.() ?? 0", move |left| {
            let _ = tell.send(left);
        });
        if asked.is_err() || told.recv_timeout(left).map_or(true, |left| settled(&left)) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

/// Whether the page's answer says that no video is still settling: a number,
/// or nothing from a page that could not tell.
#[cfg(target_os = "linux")]
fn settled(answer: &str) -> bool {
    answer
        .trim()
        .parse::<f64>()
        .map_or(true, |left| left == 0.0)
}

/// Brings the window back, from the tray, a notification or a second start.
#[cfg(desktop)]
pub(crate) fn open(app: &tauri::AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let _ = window.show();
    let _ = window.unminimize();
    let _ = window.set_focus();
    on_screen(&window, true);
}

/// Tells the page, as Android's app does (`crm:app`): no account shows
/// online, and nothing counts as read, while the window is hidden.
#[cfg(desktop)]
fn on_screen(window: &tauri::WebviewWindow, shown: bool) {
    crate::discord::set_hidden(!shown);
    let _ = window.eval(format!(
        "document.dispatchEvent(new CustomEvent('crm:app', {{ detail: {shown} }}))"
    ));
}

/// Starts what outlives the window: the tray icon and the login entry.
#[cfg(desktop)]
pub(crate) fn start(app: &tauri::AppHandle) {
    // The app may have moved (an update): the entry follows it.
    if settings(app).open_at_login {
        if let Err(error) = open_at_login_is(app, true) {
            eprintln!("open at login: {error}");
        }
    }
    #[cfg(target_os = "linux")]
    {
        quit_when_told(app);
        tauri::async_runtime::spawn(tray::run(app.clone()));
    }
}

/// Writes or removes the login entry.
#[cfg(target_os = "linux")]
fn open_at_login_is(app: &tauri::AppHandle, on: bool) -> Result<(), String> {
    let folder = app
        .path()
        .config_dir()
        .map_err(|_| "could not resolve the configuration directory".to_owned())?
        .join("autostart");
    let entry = folder.join(AUTOSTART);
    if !on {
        return match std::fs::remove_file(&entry) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                Err(format!("Could not turn off opening at login: {error}"))
            }
            _ => Ok(()),
        };
    }
    let program = program().ok_or("Could not find the app's own program.")?;
    std::fs::create_dir_all(&folder)
        .and_then(|()| std::fs::write(&entry, login_entry(&program)))
        .map_err(|error| format!("Could not turn on opening at login: {error}"))
}

#[cfg(not(target_os = "linux"))]
fn open_at_login_is(_app: &tauri::AppHandle, on: bool) -> Result<(), String> {
    if on {
        Err("Opening at login works on Linux only for now.".into())
    } else {
        Ok(())
    }
}

/// The program the person started: the Nix package's wrapper (it keeps its
/// own name as `argv[0]`), not the binary inside it, which would run
/// without its environment.
#[cfg(target_os = "linux")]
fn program() -> Option<PathBuf> {
    let called = PathBuf::from(std::env::args_os().next()?);
    if called.is_absolute() {
        return Some(called);
    }
    if called.components().count() > 1 {
        return std::env::current_dir().ok().map(|here| here.join(called));
    }
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|folder| folder.join(&called))
        .find(|path| path.is_file())
}

/// The entry's text (the Desktop Entry Specification). `Exec` quotes the
/// program, and a `%` in it is doubled.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn login_entry(program: &Path) -> String {
    let mut quoted = String::new();
    for letter in program.to_string_lossy().chars() {
        match letter {
            // Escaped for the quotes, and the backslash again for the file.
            '"' | '`' | '$' | '\\' => {
                quoted.push_str("\\\\");
                if letter == '\\' {
                    quoted.push('\\');
                }
                quoted.push(letter);
            }
            '%' => quoted.push_str("%%"),
            other => quoted.push(other),
        }
    }
    format!("[Desktop Entry]\nType=Application\nName=CRM Chat\nExec=\"{quoted}\"\nTerminal=false\n")
}

#[cfg(target_os = "linux")]
mod tray {
    use std::sync::atomic::Ordering;
    use std::time::Duration;

    use ksni::{menu::StandardItem, Icon, MenuItem, OfflineReason, TrayMethods};

    /// How often a missing tray is looked for again: at login the app may
    /// start before the desktop's panel.
    const LOOK_AGAIN: Duration = Duration::from_secs(20);

    struct Tray {
        app: tauri::AppHandle,
        icon: Vec<Icon>,
        // Messages waiting, on the icon (`notifying.rs`).
        waiting: u32,
    }

    impl ksni::Tray for Tray {
        fn id(&self) -> String {
            "app.crmchat.desktop".into()
        }

        fn title(&self) -> String {
            match self.waiting {
                0 => "CRM Chat".into(),
                count => format!("CRM Chat ({count} {})", crate::language::say("unread")),
            }
        }

        fn icon_pixmap(&self) -> Vec<Icon> {
            self.icon.clone()
        }

        fn activate(&mut self, _x: i32, _y: i32) {
            super::open(&self.app);
        }

        fn menu(&self) -> Vec<MenuItem<Self>> {
            vec![
                StandardItem {
                    label: crate::language::say("Open"),
                    activate: Box::new(|tray: &mut Self| super::open(&tray.app)),
                    ..Default::default()
                }
                .into(),
                StandardItem {
                    label: crate::language::say("Quit"),
                    activate: Box::new(|tray: &mut Self| super::quit(&tray.app)),
                    ..Default::default()
                }
                .into(),
            ]
        }

        fn watcher_online(&self) {
            super::TRAY.store(true, Ordering::SeqCst);
        }

        fn watcher_offline(&self, _reason: OfflineReason) -> bool {
            super::TRAY.store(false, Ordering::SeqCst);
            // A hidden window would have no way back.
            super::open_if_hidden(&self.app);
            true
        }
    }

    /// Shows the icon once a tray is there to hold it.
    pub(super) async fn run(app: tauri::AppHandle) {
        loop {
            let waiting = crate::notifying::waiting();
            let tray = Tray {
                app: app.clone(),
                icon: icon(&app, waiting),
                waiting,
            };
            match tray.spawn().await {
                Ok(handle) => {
                    super::TRAY.store(true, Ordering::SeqCst);
                    // The icon lives as long as its handle's service.
                    while !handle.is_closed() {
                        let changed =
                            tokio::time::timeout(LOOK_AGAIN, crate::notifying::CHANGED.notified());
                        if changed.await.is_ok() {
                            let waiting = crate::notifying::waiting();
                            let icon = icon(&app, waiting);
                            handle
                                .update(|tray: &mut Tray| {
                                    tray.waiting = waiting;
                                    tray.icon = icon;
                                })
                                .await;
                        }
                    }
                    super::TRAY.store(false, Ordering::SeqCst);
                    super::open_if_hidden(&app);
                }
                // No session bus: there will be none for this process.
                Err(ksni::Error::Dbus(_)) => return,
                Err(_) => tokio::time::sleep(LOOK_AGAIN).await,
            }
        }
    }

    /// The window's icon as the tray takes it (ARGB), with the count on it.
    fn icon(app: &tauri::AppHandle, waiting: u32) -> Vec<Icon> {
        app.default_window_icon()
            .map(|icon| Icon {
                width: i32::try_from(icon.width()).unwrap_or_default(),
                height: i32::try_from(icon.height()).unwrap_or_default(),
                data: super::argb(&crate::notifying::badged(
                    icon.rgba(),
                    icon.width(),
                    icon.height(),
                    waiting,
                )),
            })
            .into_iter()
            .collect()
    }
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn argb(rgba: &[u8]) -> Vec<u8> {
    rgba.as_chunks::<4>()
        .0
        .iter()
        .flat_map(|dot| [dot[3], dot[0], dot[1], dot[2]])
        .collect()
}

#[cfg(target_os = "linux")]
fn open_if_hidden(app: &tauri::AppHandle) {
    let hidden = app
        .get_webview_window("main")
        .is_some_and(|window| matches!(window.is_visible(), Ok(false)));
    if hidden {
        open(app);
    }
}

#[cfg(test)]
mod tests {
    #[cfg(target_os = "linux")]
    use super::settled;
    use super::{argb, hides, login_entry, read, Settings};
    use std::path::Path;

    #[test]
    fn closing_hides_only_where_a_tray_brings_the_window_back() {
        let on = Settings::default();
        assert!(on.close_to_tray && !on.open_at_login);
        assert!(hides(on, true));
        assert!(!hides(on, false));
        let off = Settings {
            close_to_tray: false,
            ..on
        };
        assert!(!hides(off, true));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn quitting_waits_only_for_videos_the_page_counts() {
        assert!(!settled("3"));
        assert!(!settled(" 1 "));
        assert!(settled("0"));
        // A page that did not start, or failed.
        assert!(settled("null") && settled("") && settled("undefined"));
    }

    #[test]
    fn settings_from_an_older_file_keep_the_defaults() {
        let path = std::env::temp_dir().join(format!("crm-desktop-{}.json", std::process::id()));
        std::fs::write(&path, r#"{"openAtLogin":true}"#).expect("write");
        let settings = read(&path);
        assert!(settings.close_to_tray && settings.open_at_login);
        std::fs::remove_file(&path).expect("remove");
        assert_eq!(read(&path), Settings::default());
    }

    #[test]
    fn the_login_entry_quotes_the_program() {
        assert!(login_entry(Path::new("/nix/store/x/bin/crm-chat-desktop"))
            .contains("\nExec=\"/nix/store/x/bin/crm-chat-desktop\"\n"));
        assert!(login_entry(Path::new("/a b/100%$x")).contains("\nExec=\"/a b/100%%\\\\$x\"\n"));
    }

    #[test]
    fn the_icon_is_argb() {
        assert_eq!(argb(&[1, 2, 3, 4, 5, 6, 7, 8]), [4, 1, 2, 3, 8, 5, 6, 7]);
    }
}
