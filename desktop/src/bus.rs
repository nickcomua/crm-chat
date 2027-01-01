//! The desktop session's D-Bus, on Linux: the app's own notifications, and
//! one app per data directory. A window hidden in the tray makes a second
//! start likely, and two processes on one account's files break it, so the
//! second start shows the first one's window and ends.
//!
//! Without a session bus there are no notifications, and nothing else
//! changes.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use futures_util::StreamExt;
use tokio::sync::OnceCell;
use zbus::fdo::{RequestNameFlags, RequestNameReply};
use zbus::zvariant::Value;
use zbus::Connection;

const OBJECT: &str = "/app/crmchat/desktop";

/// The longest the start waits for the bus.
const START_LIMIT: Duration = Duration::from_secs(3);

static BUS: OnceLock<Connection> = OnceLock::new();
static APP: OnceLock<tauri::AppHandle> = OnceLock::new();

/// What the second start asks of the first.
struct Running;

#[zbus::interface(name = "app.crmchat.desktop.Running")]
impl Running {
    fn open(&self) {
        if let Some(app) = APP.get() {
            crate::background::open(app);
        }
    }

    /// The files the second start was given (opened.rs).
    fn open_files(&self, files: Vec<String>) {
        let any = crate::opened::add(files);
        if let Some(app) = APP.get() {
            crate::background::open(app);
            if any {
                crate::opened::tell(app);
            }
        }
    }
}

/// The name an app on `data` holds: test runs and a second user's data
/// have names of their own.
fn name_for(data: &Path) -> String {
    use sha2::{Digest, Sha256};
    let hash = Sha256::digest(data.to_string_lossy().as_bytes());
    let short: String = hash
        .iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect();
    format!("app.crmchat.desktop.on_{short}")
}

/// Whether this process may use `data`. When another one does, its window
/// is brought up instead, with the `files` this one was given.
pub(crate) async fn alone(data: &Path, files: &[String]) -> bool {
    match tokio::time::timeout(START_LIMIT, claim(data, files)).await {
        Ok(Ok(alone)) => alone,
        // No bus, or one that does not answer: as before there was a check.
        Ok(Err(_)) | Err(_) => true,
    }
}

async fn claim(data: &Path, files: &[String]) -> zbus::Result<bool> {
    let bus = Connection::session().await?;
    bus.object_server().at(OBJECT, Running).await?;
    let name = name_for(data);
    let reply = bus
        .request_name_with_flags(name.as_str(), RequestNameFlags::DoNotQueue.into())
        .await;
    let taken = match reply {
        Ok(RequestNameReply::PrimaryOwner | RequestNameReply::AlreadyOwner) => false,
        Ok(_) | Err(zbus::Error::NameTaken) => true,
        Err(error) => return Err(error),
    };
    if taken {
        if !files.is_empty() {
            let given = bus
                .call_method(
                    Some(name.as_str()),
                    OBJECT,
                    Some("app.crmchat.desktop.Running"),
                    "OpenFiles",
                    &(files,),
                )
                .await;
            // One of an earlier version takes no files, and only opens.
            if given.is_ok() {
                return Ok(false);
            }
        }
        bus.call_method(
            Some(name.as_str()),
            OBJECT,
            Some("app.crmchat.desktop.Running"),
            "Open",
            &(),
        )
        .await?;
        return Ok(false);
    }
    let _ = BUS.set(bus);
    Ok(true)
}

/// The app whose window the bus opens.
pub(crate) fn serve(app: &tauri::AppHandle) {
    let _ = APP.set(app.clone());
}

/// What each notification that is up opens.
static UP: Mutex<Option<HashMap<u32, String>>> = Mutex::new(None);

fn up<T>(work: impl FnOnce(&mut HashMap<u32, String>) -> T) -> T {
    let mut up = UP.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    work(up.get_or_insert_with(HashMap::new))
}

/// The listener for clicks, started with the first notification.
static CLICKS: OnceCell<()> = OnceCell::const_new();

const SERVICE: &str = "org.freedesktop.Notifications";
const SERVICE_PATH: &str = "/org/freedesktop/Notifications";

/// Shows a notification; a click opens the app on `opens` (a chat id, or
/// `reminder:<id>`). One that opens the same takes the place of the last.
/// `picture`: the chat's, a PNG as a data address.
pub(crate) async fn notify(
    title: &str,
    line: &str,
    opens: &str,
    picture: Option<&str>,
) -> zbus::Result<()> {
    let (title, line) = crate::app_lock::words(opens, title, line);
    let bus = BUS
        .get()
        .ok_or_else(|| zbus::Error::Failure("no session bus".into()))?;
    let service = zbus::Proxy::new(bus, SERVICE, SERVICE_PATH, SERVICE).await?;
    CLICKS
        .get_or_try_init(|| async {
            let mut signals = service.receive_all_signals().await?;
            tauri::async_runtime::spawn(async move {
                while let Some(signal) = signals.next().await {
                    heard(&signal);
                }
            });
            Ok::<_, zbus::Error>(())
        })
        .await?;
    let mut hints: HashMap<&str, Value> = HashMap::from([
        ("category", Value::from("im")),
        ("desktop-entry", Value::from("app.crmchat.desktop")),
    ]);
    let picture = picture.and_then(crate::notifying::png);
    if let Some(file) = picture.and_then(|png| pictures()?.keep(opens, &png)) {
        hints.insert(
            "image-path",
            Value::from(format!("file://{}", file.display())),
        );
    }
    let before = up(|up| {
        up.iter()
            .find_map(|(id, known)| (known == opens).then_some(*id))
    });
    let id: u32 = service
        .call(
            "Notify",
            &(
                "CRM Chat",
                before.unwrap_or(0),
                "",
                title,
                plain(&line).as_str(),
                ["default", crate::language::say("Open").as_str()].as_slice(),
                hints,
                -1_i32,
            ),
        )
        .await?;
    up(|up| {
        // A server that does not replace answers another number.
        up.retain(|_, known| known != opens);
        up.insert(id, opens.to_owned())
    });
    Ok(())
}

/// The pictures of the notifications that are up, as files: the desktop reads
/// them from there. In the session's own folder, which only this user reads
/// and which goes with the session.
struct Pictures(std::path::PathBuf);

fn pictures() -> Option<Pictures> {
    let session = std::env::var_os("XDG_RUNTIME_DIR").filter(|path| !path.is_empty())?;
    Some(Pictures(
        std::path::Path::new(&session).join("crm-chat-notices"),
    ))
}

impl Pictures {
    fn file(&self, opens: &str) -> std::path::PathBuf {
        use sha2::Digest;
        let name = sha2::Sha256::digest(opens.as_bytes());
        let name: String = name.iter().map(|byte| format!("{byte:02x}")).collect();
        self.0.join(format!("{name}.png"))
    }

    /// None where it cannot be kept: the notification goes without.
    fn keep(&self, opens: &str, png: &[u8]) -> Option<std::path::PathBuf> {
        let file = self.file(opens);
        std::fs::create_dir_all(&self.0).ok()?;
        crm_chat_network::whole::write(&file, png).ok()?;
        Some(file)
    }

    fn drop_one(&self, opens: &str) {
        let _ = std::fs::remove_file(self.file(opens));
    }
}

/// Takes down the notification that opens this, if it is up.
pub(crate) async fn close(opens: &str) {
    if let Some(pictures) = pictures() {
        pictures.drop_one(opens);
    }
    let ids: Vec<u32> = up(|up| {
        let ids = up
            .iter()
            .filter(|(_, known)| *known == opens)
            .map(|(id, _)| *id)
            .collect();
        up.retain(|_, known| known != opens);
        ids
    });
    let Some(bus) = BUS.get() else { return };
    for id in ids {
        // One closed by hand meanwhile is an error, and gone all the same.
        let _ = bus
            .call_method(
                Some(SERVICE),
                SERVICE_PATH,
                Some(SERVICE),
                "CloseNotification",
                &(id,),
            )
            .await;
    }
}

/// The count on the app's icon, in panels and docks that show one.
pub(crate) async fn count(waiting: u32) {
    let Some(bus) = BUS.get() else { return };
    let shown: HashMap<&str, Value> = HashMap::from([
        ("count", Value::from(i64::from(waiting))),
        ("count-visible", Value::from(waiting > 0)),
    ]);
    let _ = bus
        .emit_signal(
            None::<&str>,
            "/app/crmchat/desktop",
            "com.canonical.Unity.LauncherEntry",
            "Update",
            &("application://app.crmchat.desktop.desktop", shown),
        )
        .await;
}

/// Takes the words out of the notifications that are up: the app was locked.
pub(crate) async fn hide_words() {
    let Some(bus) = BUS.get() else { return };
    for (id, opens) in up(|up| up.clone()) {
        let (title, line) = crate::app_lock::bare(&opens);
        if let Some(pictures) = pictures() {
            pictures.drop_one(&opens);
        }
        let hints: HashMap<&str, Value> = HashMap::from([
            ("category", Value::from("im")),
            ("desktop-entry", Value::from("app.crmchat.desktop")),
            ("suppress-sound", Value::from(true)),
        ]);
        let answer = bus
            .call_method(
                Some(SERVICE),
                SERVICE_PATH,
                Some(SERVICE),
                "Notify",
                &(
                    "CRM Chat",
                    id,
                    "",
                    title,
                    line,
                    ["default", crate::language::say("Open").as_str()].as_slice(),
                    hints,
                    -1_i32,
                ),
            )
            .await;
        // One that was closed meanwhile may come back under a new number.
        if let Ok(new) = answer.and_then(|reply| reply.body().deserialize::<u32>()) {
            up(|up| {
                up.remove(&id);
                up.insert(new, opens)
            });
        }
    }
}

fn heard(signal: &zbus::Message) {
    let header = signal.header();
    match header.member().map(|member| member.as_str()) {
        Some("ActionInvoked") => {
            if let Ok((id, _action)) = signal.body().deserialize::<(u32, String)>() {
                if let (Some(opens), Some(app)) = (up(|up| up.remove(&id)), APP.get()) {
                    crate::background::open(app);
                    crate::later::clicked(app, opens);
                }
            }
        }
        Some("NotificationClosed") => {
            if let Ok((id, _reason)) = signal.body().deserialize::<(u32, u32)>() {
                up(|up| up.remove(&id));
            }
        }
        _ => {}
    }
}

/// A notification's body may be read as markup: a message is text.
fn plain(line: &str) -> String {
    line.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::{name_for, plain, Pictures};
    use std::path::Path;

    #[test]
    fn a_message_is_never_markup() {
        assert_eq!(
            plain("a < b & <b>c</b>"),
            "a &lt; b &amp; &lt;b&gt;c&lt;/b&gt;"
        );
    }

    #[test]
    fn a_chat_has_one_picture_while_its_notification_is_up() {
        let folder = std::env::temp_dir().join(format!("crm-chat-pictures-{}", std::process::id()));
        let pictures = Pictures(folder.clone());
        let file = pictures.keep("a:+15550001111", b"one").expect("kept");
        assert!(!file.display().to_string().contains("555"));
        assert_eq!(pictures.keep("a:+15550001111", b"two"), Some(file.clone()));
        assert_eq!(std::fs::read(&file).expect("read"), b"two");
        pictures.drop_one("a:+15550001111");
        assert!(!file.exists());
        std::fs::remove_dir_all(folder).expect("the folder goes");
    }

    #[test]
    fn each_data_directory_has_its_own_name() {
        let one = name_for(Path::new("/home/a/data"));
        assert_eq!(one, name_for(Path::new("/home/a/data")));
        assert_ne!(one, name_for(Path::new("/home/b/data")));
        assert!(zbus::names::WellKnownName::try_from(one).is_ok());
    }
}
