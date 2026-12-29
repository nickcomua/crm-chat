//! One dispatcher for every network on the trait (`crm_chat_network::Network`,
//! decision 11 of `docs/plans/network-contract.md`).
//!
//! A network is *registered* once it implements the trait: its line in
//! [`registrations`] makes it from the app's data directory. The shell then
//! answers its `<network>_<command>`s here, for every command of the
//! contract ([`crate::contract::COMMANDS`]), by calling the trait: the
//! arguments are the page's (camelCase, `id` first) and the answer the
//! trait's, as JSON. A capability command on a network without that
//! capability answers `Error::unsupported`. A network not registered yet
//! keeps its own command module (`whatsapp.rs`, …), as do the commands the
//! dispatcher does not know (`networks.rs`'s `handler` falls back to them).
//!
//! The app manifest has every contract command of every network
//! (`build.rs`); [`allow`] grants the registered networks' to the main
//! window when the app starts, so a network needs no line in
//! `capabilities/default.json` either.

use std::path::Path;
use std::sync::{Arc, OnceLock};

use crm_chat_core::{
    Activity, BackupMethod, Contact, Forward, LivePoint, NewLocation, NewPoll, PushAddress,
    Schedule, SendOptions, SharedKind, StickerItem, Upload,
};
use crm_chat_network::{vocabulary, Error, LoginInput, LoginKind, LoginMethod, Network, Result};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::contract::COMMANDS;

/// How a registered network is made from the app's data directory (the
/// directory `<app data>`, whose `<network>/` the network keeps its
/// accounts in).
pub(crate) type Make = fn(&Path) -> Arc<dyn Network>;

/// The networks on the trait. A network moved onto the trait adds one line,
/// the same instance its push handling and old commands use, e.g.
/// `|data| crate::messenger::accounts_at(data.join("messenger")),`.
///
/// A test build has the mock alone: no real network's client is even made.
fn registrations() -> Vec<Make> {
    #[allow(unused_mut)]
    let mut made: Vec<Make> = vec![
        |data| crate::messenger::accounts_at(data.join("messenger")),
        |data| crate::instagram::accounts_at(data.join("instagram")),
        |data| crate::whatsapp::accounts_at(data.join("whatsapp")),
        |data| crate::tiktok::accounts_at(data.join("tiktok")),
        |data| crate::discord::accounts_at(data.join("discord")),
    ];
    made.extend(crate::kit_networks::registrations());
    #[cfg(feature = "mock-network")]
    {
        made.clear();
        made.extend(crate::mock::registration());
    }
    made
}

/// The registered networks, by `Network::network()` name.
pub(crate) struct Registry {
    networks: Vec<Arc<dyn Network>>,
}

impl Registry {
    /// The registry of `networks`, one per name: when two answer the same
    /// `Network::network()`, the later one stands in for the earlier. A test
    /// build registers the mock last, so it takes the place of the real
    /// network it poses as (`mock.rs`) and the two never share a prefix.
    pub(crate) fn new(networks: Vec<Arc<dyn Network>>) -> Self {
        let mut kept: Vec<Arc<dyn Network>> = Vec::new();
        for network in networks {
            if let Some(at) = kept
                .iter()
                .position(|known| known.network() == network.network())
            {
                eprintln!(
                    "{} is registered twice; the later registration stands in",
                    network.network().as_str()
                );
                kept.remove(at);
            }
            kept.push(network);
        }
        Self { networks: kept }
    }

    /// The network whose name is `name` (Android's push service, the
    /// `tdfile:` protocol).
    pub(crate) fn get(&self, name: &str) -> Option<&Arc<dyn Network>> {
        self.networks
            .iter()
            .find(|network| network.network().as_str() == name)
    }

    /// Every registered network.
    pub(crate) fn all(&self) -> impl Iterator<Item = &Arc<dyn Network>> {
        self.networks.iter()
    }

    /// Where a file of an account open on one of these networks is,
    /// downloading it first; `None` for any other account. A file's address
    /// (`tdfile:`, media_server.rs) names its account, not its network.
    pub(crate) async fn file_path(
        &self,
        account: &str,
        file_id: i32,
    ) -> Option<std::result::Result<String, String>> {
        for network in self.all() {
            if network.connection(account).await.is_ok() {
                let path = network.file_path(account, file_id).await;
                return Some(path.map_err(|error| error.to_string()));
            }
        }
        None
    }

    /// The registered network a command is for and the contract command it
    /// asks for: `("mock", "messages")` for `mock_messages`. `None` when the
    /// prefix is not a registered network or the rest is not a contract
    /// command: the command goes to the network's own module then.
    pub(crate) fn route(&self, command: &str) -> Option<(&Arc<dyn Network>, &'static str)> {
        self.networks.iter().find_map(|network| {
            let rest = command
                .strip_prefix(network.network().as_str())?
                .strip_prefix('_')?;
            let known = COMMANDS.iter().find(|known| **known == rest)?;
            Some((network, *known))
        })
    }

    /// [`Registry::route`] for the shell's invoke handler (`networks.rs`):
    /// also `None` for a window-login network's [`WINDOW_LOGIN_COMMANDS`]
    /// when `own_module(network)`, the shell having that network's own
    /// module. The trait's `begin_login` only answers "open a window"
    /// (`AuthStep::Window`); the module (`messenger_login.rs`,
    /// `instagram_login.rs`, `tiktok_login.rs`) is what opens, reads and
    /// closes it.
    ///
    /// TODO: one login window for every such network, driven by the
    /// trait's `login_page` and `finish_window`, so these commands go to
    /// the trait too (docs/plans/network-contract.md).
    pub(crate) fn route_from_page(
        &self,
        command: &str,
        own_module: impl Fn(crm_chat_core::Network) -> bool,
    ) -> Option<(&Arc<dyn Network>, &'static str)> {
        let (network, known) = self.route(command)?;
        let window = network.login_kinds().contains(&LoginKind::Window);
        if window && WINDOW_LOGIN_COMMANDS.contains(&known) && own_module(network.network()) {
            return None;
        }
        Some((network, known))
    }
}

/// The login commands a window-login network's own shell module keeps
/// ([`Registry::route_from_page`]).
pub(crate) const WINDOW_LOGIN_COMMANDS: [&str; 3] = ["begin_login", "poll", "logout"];

/// Where ghost mode was on last, as kept in the app's data folder.
pub(crate) fn kept_ghost(data: &Path) -> crm_chat_network::GhostRules {
    use crm_chat_share::ghost::{Rules, FILE};
    Rules::read(&data.join(FILE)).shared()
}

static REGISTRY: OnceLock<Registry> = OnceLock::new();

/// The registered networks, made on `data` (the app data directory) the
/// first time. The window and Android's push service share them.
pub(crate) fn registry_at(data: &Path) -> &'static Registry {
    REGISTRY.get_or_init(|| {
        let registry = Registry::new(registrations().into_iter().map(|make| make(data)).collect());
        // Before any account connects: the page tells of ghost mode later.
        let rules = kept_ghost(data);
        for network in registry.all() {
            if let Some(ghosts) = network.ghosts() {
                ghosts.keep(std::sync::Arc::clone(&rules));
            }
        }
        registry
    })
}

/// The registered networks of the app's data directory, if it has one.
pub(crate) fn registry(app: &tauri::AppHandle) -> Option<&'static Registry> {
    use tauri::Manager;
    if let Some(registry) = REGISTRY.get() {
        return Some(registry);
    }
    Some(registry_at(&app.path().app_data_dir().ok()?))
}

/// The registered networks, if any were made in this process.
pub(crate) fn registered() -> Option<&'static Registry> {
    REGISTRY.get()
}

/// The permission that lets the page call `command`.
#[cfg(feature = "mock-network")]
fn permission(command: &str) -> String {
    format!("allow-{}", command.replace('_', "-"))
}

/// Lets the main window call the registered networks' commands (and, in a
/// test build, the test-only ones). The app manifest has them all
/// (`build.rs`); a network it does not know is left out, with a word.
pub(crate) fn allow(app: &tauri::AppHandle) -> tauri::Result<()> {
    use tauri::Manager;
    let mut capability = tauri::ipc::CapabilityBuilder::new("networks-on-the-trait").window("main");
    let mut any = false;
    for network in registry(app).into_iter().flat_map(Registry::all) {
        let name = network.network().as_str();
        if !crate::contract::NETWORKS.contains(&name) {
            eprintln!(
                "{name} is registered but not in build.rs's manifest; its commands stay closed"
            );
            continue;
        }
        // Every contract command of the network (`build.rs`).
        capability = capability.permission(format!("{name}-contract"));
        any = true;
    }
    // A test build's page may ask for any network: the shell itself says
    // that it reaches none (`mock::answer`).
    #[cfg(feature = "mock-network")]
    for name in crate::contract::NETWORKS {
        capability = capability.permission(format!("{name}-contract"));
    }
    #[cfg(feature = "mock-network")]
    for command in crate::mock::TEST_COMMANDS {
        capability = capability.permission(permission(command));
        any = true;
    }
    if any {
        app.add_capability(capability)?;
    }
    Ok(())
}

/// The command the page may also send as raw bytes ([`piece`]).
pub(crate) const UPLOAD_PART: &str = "upload_part";

/// A piece of a file as the Linux app's page sends it (`web/src/upload.ts`):
/// the bytes themselves, and the rest of `upload_part`'s arguments as
/// headers. The page is spared making base64 and JSON of the whole file.
fn piece(bytes: &[u8], headers: &tauri::http::HeaderMap) -> Args {
    use base64::{engine::general_purpose::STANDARD, Engine};
    let header = |name: &str| headers.get(name).and_then(|value| value.to_str().ok());
    let mut args = Map::new();
    if let Some(id) = header("piece-account") {
        args.insert("id".into(), id.into());
    }
    if let Some(part) = header("piece-part") {
        args.insert("part".into(), part.into());
    }
    if let Some(offset) = header("piece-offset").and_then(|offset| offset.parse::<u64>().ok()) {
        args.insert("offset".into(), offset.into());
    }
    args.insert("data".into(), STANDARD.encode(bytes).into());
    Args(args)
}

/// What a person says and does: the page shows it at once, so an app that
/// closes hands it to the network first ([`handed_over`]).
const SAID: &[&str] = &[
    "send_message",
    "send_media",
    "send_album",
    "send_sticker",
    "send_poll",
    "send_location",
    "send_contact",
    "forward_messages",
    "resend",
    "edit_message",
    "delete_messages",
    "react",
    "vote",
    "reschedule",
    "set_draft",
    "reply_to_story",
    "react_to_story",
];

/// How many of [`SAID`] the networks are answering now.
static SAYING: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// One of [`SAYING`], while it lives.
struct Saying;

impl Saying {
    fn of(command: &str) -> Option<Self> {
        SAID.contains(&command).then(|| {
            SAYING.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Self
        })
    }
}

impl Drop for Saying {
    fn drop(&mut self) {
        SAYING.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}

/// How long a closing app waits for what the person has just said. A text
/// that needs longer comes back to its message field at the next start
/// (web/src/unsentTexts.ts).
pub(crate) const HAND_OVER_WITHIN: std::time::Duration = std::time::Duration::from_secs(3);

/// Waits until the networks have what the person said, or a while.
pub(crate) async fn handed_over() {
    let done = async {
        while SAYING.load(std::sync::atomic::Ordering::SeqCst) > 0 {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    };
    let _ = tokio::time::timeout(HAND_OVER_WITHIN, done).await;
}

/// Answers `invoke` with `network`'s `command` (a contract command).
pub(crate) fn invoke(
    network: Arc<dyn Network>,
    command: &'static str,
    invoke: tauri::ipc::Invoke<tauri::Wry>,
) {
    let args = match invoke.message.payload() {
        tauri::ipc::InvokeBody::Json(Value::Object(args)) => Args(args.clone()),
        tauri::ipc::InvokeBody::Json(Value::Null) => Args(Map::new()),
        tauri::ipc::InvokeBody::Raw(bytes) if command == UPLOAD_PART => {
            piece(bytes, invoke.message.headers())
        }
        // The same when Tauri could not post the body as it is.
        tauri::ipc::InvokeBody::Json(Value::Array(bytes)) if command == UPLOAD_PART => {
            let bytes: Vec<u8> = bytes
                .iter()
                .filter_map(|byte| u8::try_from(byte.as_u64()?).ok())
                .collect();
            piece(&bytes, invoke.message.headers())
        }
        _ => {
            invoke
                .resolver
                .reject(format!("{command} takes its arguments as JSON"));
            return;
        }
    };
    use tauri::Manager;
    let app = invoke.message.webview().app_handle().clone();
    let saying = Saying::of(command);
    invoke.resolver.respond_async(crate::on_heap(async move {
        let _saying = saying;
        let window = crate::trait_login::page(network.network()).is_some()
            && WINDOW_LOGIN_COMMANDS.contains(&command);
        let answer = if command == "save_file" {
            save_file(&app, &*network, &args).await
        } else if window {
            window_login(&app, &network, command, &args).await
        } else {
            call(&*network, command, &args).await
        };
        answer.map_err(tauri::ipc::InvokeError::from)
    }));
}

/// A [`WINDOW_LOGIN_COMMANDS`] command of a network whose login window
/// this shell opens from the trait (`trait_login.rs`).
async fn window_login(
    app: &tauri::AppHandle,
    network: &Arc<dyn Network>,
    command: &str,
    a: &Args,
) -> Result<Value> {
    let id = a.id()?;
    match command {
        "begin_login" => {
            let method = match a.opt::<LoginMethod>("method")? {
                Some(method) => method,
                None => default_method(network.login_kinds())?,
            };
            said_again(&**network, &id, a)?;
            let again = a.opt::<String>("again")?;
            let begun = crate::trait_login::begin(app, network, &id, method, again.as_deref());
            json(begun.await?)
        }
        "poll" => json(crate::trait_login::poll(app, network, &id).await?),
        "logout" => json(crate::trait_login::logout(app, network, &id).await?),
        other => Err(Error::new(format!("{other} is not a login command"))),
    }
}

/// `save_file(id, fileId, name)`: the shell's, from the network's
/// `file_path`; answers where it went.
async fn save_file(app: &tauri::AppHandle, network: &dyn Network, args: &Args) -> Result<Value> {
    let source = network.file_path(&args.id()?, args.req("fileId")?).await?;
    let saved = crate::save_to_downloads(app, source, args.req("name")?).await?;
    json(saved)
}

/// A command's arguments as the page sends them (camelCase).
#[derive(Debug, Clone, Default)]
pub(crate) struct Args(pub(crate) Map<String, Value>);

impl Args {
    /// A required argument.
    fn req<T: DeserializeOwned>(&self, key: &str) -> Result<T> {
        match self.0.get(key) {
            None | Some(Value::Null) => Err(Error::new(format!("missing required key {key}"))),
            Some(value) => serde_json::from_value(value.clone())
                .map_err(|error| Error::new(format!("invalid argument {key}: {error}"))),
        }
    }

    /// An argument that may be absent (or null).
    fn opt<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>> {
        match self.0.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(_) => self.req(key).map(Some),
        }
    }

    /// The account: `id`.
    fn id(&self) -> Result<String> {
        self.req("id")
    }

    fn chat(&self) -> Result<String> {
        self.req("chatId")
    }

    fn message(&self) -> Result<String> {
        self.req("messageId")
    }
}

fn json<T: serde::Serialize>(value: T) -> Result<Value> {
    serde_json::to_value(value).map_err(|error| Error::new(error.to_string()))
}

/// A capability the network has, or `unsupported` by its name.
fn has<'a, T: ?Sized>(capability: Option<&'a T>, name: &str) -> Result<&'a T> {
    capability.ok_or_else(|| Error::unsupported(name))
}

/// How a login begins when the page names no method: the network's first
/// way that needs nothing typed (a QR code or its login window).
fn default_method(kinds: &[LoginKind]) -> Result<LoginMethod> {
    kinds
        .iter()
        .find_map(|kind| match kind {
            LoginKind::Qr => Some(LoginMethod::Qr),
            LoginKind::Window => Some(LoginMethod::Window),
            LoginKind::Code | LoginKind::PairCode | LoginKind::Password | LoginKind::Keys => None,
        })
        .ok_or_else(|| Error::new("this network needs something typed to log in"))
}

/// Tells the network whom the login `id` is for, when the page says so
/// (`again`, from "Log in again"), and whether it is to work beside the
/// network's website (`beside`).
fn said_again(network: &dyn Network, id: &str, a: &Args) -> Result<()> {
    if let Some(account) = a.opt::<String>("again")? {
        network.logs_in_again(id, &account);
    }
    network.logs_in_beside(id, a.opt("beside")?.unwrap_or(false));
    Ok(())
}

/// Calls the trait for `command` (one of [`COMMANDS`] but `save_file`, which
/// needs the shell) with the page's `args`; answers its JSON.
pub(crate) async fn call(network: &dyn Network, command: &str, a: &Args) -> Result<Value> {
    use vocabulary as v;
    let n = network;
    match command {
        // The core.
        "restore" => json(n.restore().await?),
        "logout" => json(n.logout(&a.id()?).await?),
        "load_account" => json(n.load_account(&a.id()?).await?),
        "begin_login" => {
            // Telegram's page sends `qr` and `phone`; the others nothing.
            let method = match (a.opt::<LoginMethod>("method")?, a.opt::<bool>("qr")?) {
                (Some(method), _) => method,
                (None, Some(true)) => LoginMethod::Qr,
                (None, Some(false)) => LoginMethod::Phone {
                    phone: a.req("phone")?,
                },
                (None, None) => default_method(n.login_kinds())?,
            };
            said_again(n, &a.id()?, a)?;
            json(n.begin_login(&a.id()?, method).await?)
        }
        "submit" => json(n.submit(&a.id()?, a.req::<LoginInput>("input")?).await?),
        "submit_code" => json(
            n.submit(
                &a.id()?,
                LoginInput::Code {
                    code: a.req("code")?,
                },
            )
            .await?,
        ),
        "submit_email" => json(
            n.submit(
                &a.id()?,
                LoginInput::Email {
                    address: a.req("address")?,
                },
            )
            .await?,
        ),
        "submit_password" => json(
            n.submit(
                &a.id()?,
                LoginInput::Password {
                    password: a.req("password")?,
                },
            )
            .await?,
        ),
        "poll" => json(n.poll(&a.id()?).await?),
        "connection" => json(n.connection(&a.id()?).await?),
        "network_changed" => json(n.network_changed(&a.id()?).await?),
        "try_again" => json(n.try_again(&a.id()?).await?),
        "more_chats" => json(
            n.more_chats(&a.id()?, a.opt("all")?.unwrap_or(false))
                .await?,
        ),
        "chat_previews" => json(n.chat_previews(&a.id()?).await?),
        "messages" => json(
            n.messages(&a.id()?, &a.chat()?, a.opt::<String>("before")?.as_deref())
                .await?,
        ),
        "updates" => json(
            n.updates(&a.id()?, a.opt::<bool>("first")? == Some(true))
                .await?,
        ),
        "send_message" => json(
            n.send_message(
                &a.id()?,
                &a.chat()?,
                &a.req::<String>("text")?,
                a.opt::<String>("replyTo")?.as_deref(),
                &a.opt::<SendOptions>("options")?.unwrap_or_default(),
            )
            .await?,
        ),
        "mark_read" => json(
            n.mark_read(&a.id()?, &a.chat()?, &a.req::<Vec<String>>("messageIds")?)
                .await?,
        ),
        "react" => json(
            n.react(
                &a.id()?,
                &a.chat()?,
                &a.message()?,
                &a.req::<String>("emoji")?,
                a.req("add")?,
            )
            .await?,
        ),
        "set_draft" => json(
            n.set_draft(&a.id()?, &a.chat()?, &a.req::<String>("text")?)
                .await?,
        ),
        "message_actions" => json(
            n.message_actions(&a.id()?, &a.chat()?, &a.message()?)
                .await?,
        ),
        "file" => json(n.file(&a.id()?, a.req("fileId")?).await?),
        "file_path" => json(n.file_path(&a.id()?, a.req("fileId")?).await?),
        "upload_part" => json(
            n.upload_part(
                &a.id()?,
                a.opt::<String>("part")?.as_deref(),
                a.req("offset")?,
                &a.req::<String>("data")?,
            )
            .await?,
        ),
        "upload_abort" => json(n.upload_abort(&a.id()?, &a.req::<String>("part")?).await?),
        "send_media" => json(
            n.send_media(&a.id()?, &a.chat()?, a.req::<Upload>("upload")?)
                .await?,
        ),
        "set_push_address" => json(
            n.set_push_address(&a.id()?, a.opt::<PushAddress>("address")?)
                .await?,
        ),
        "set_ghost" => json(n.set_ghost(&a.id()?, a.req("on")?).await?),

        // Capabilities.
        "edit_message" => json(
            has(n.edits(), v::EDIT)?
                .edit_message(
                    &a.id()?,
                    &a.chat()?,
                    &a.message()?,
                    &a.req::<String>("text")?,
                )
                .await?,
        ),
        "delete_messages" => {
            let deletes = has(n.deletes(), v::DELETE)?;
            // A failed send given up is deleted for everyone, as Telegram's.
            let revoke = a.opt::<bool>("revoke")? != Some(false);
            json(
                deletes
                    .delete_messages(
                        &a.id()?,
                        &a.chat()?,
                        &a.req::<Vec<String>>("messageIds")?,
                        revoke,
                    )
                    .await?,
            )
        }
        "delete_chat" => json(
            has(n.delete_chats(), v::DELETE_CHAT)?
                .delete_chat(&a.id()?, &a.chat()?, a.req("revoke")?)
                .await?,
        ),
        "forward_messages" => json(
            has(n.forwards(), v::FORWARD)?
                .forward_messages(
                    &a.id()?,
                    &a.req::<String>("fromChatId")?,
                    &a.req::<Vec<String>>("messageIds")?,
                    &a.req::<String>("toChatId")?,
                )
                .await?,
        ),
        "forward_target" => json(
            has(n.forwards(), v::FORWARD)?
                .forward_target(&a.id()?, &a.req::<Forward>("forward")?)
                .await?,
        ),
        "resend" => json(
            has(n.resending(), v::RESEND)?
                .resend(&a.id()?, &a.chat()?, &a.req::<Vec<String>>("messageIds")?)
                .await?,
        ),
        "send_album" => json(
            has(n.albums(), v::ALBUMS)?
                .send_album(&a.id()?, &a.chat()?, a.req::<Vec<Upload>>("uploads")?)
                .await?,
        ),
        "chat_action" => json(
            has(n.typing(), v::TYPING)?
                .chat_action(&a.id()?, &a.chat()?, a.req::<Activity>("action")?)
                .await?,
        ),
        "presence" => json(
            has(n.online_status(), v::PRESENCE)?
                .presence(&a.id()?, &a.chat()?)
                .await?,
        ),
        "set_online" => json(n.set_in_use(&a.id()?, a.req("online")?).await?),
        "pinned_message" => json(
            has(n.message_pins(), v::PIN_MESSAGES)?
                .pinned_message(&a.id()?, &a.chat()?)
                .await?,
        ),
        "set_message_pinned" => json(
            has(n.message_pins(), v::PIN_MESSAGES)?
                .set_message_pinned(&a.id()?, &a.chat()?, &a.message()?, a.req("pinned")?)
                .await?,
        ),
        "set_pinned" => json(
            has(n.pin_chats(), v::PIN_CHATS)?
                .set_pinned(&a.id()?, &a.chat()?, a.req("pinned")?, a.req("archived")?)
                .await?,
        ),
        "set_archived" => json(
            has(n.archive(), v::ARCHIVE)?
                .set_archived(&a.id()?, &a.chat()?, a.req("archived")?)
                .await?,
        ),
        "set_muted" => json(
            has(n.mute(), v::MUTE)?
                .set_muted(&a.id()?, &a.chat()?, a.req("muted")?)
                .await?,
        ),
        "set_chat_read" => {
            let (id, chat, read) = (a.id()?, a.chat()?, a.req("read")?);
            match n.mark_unread() {
                Some(marks) => json(marks.set_chat_read(&id, &chat, read).await?),
                // Every network reads a chat, by its newest messages.
                None if read => json(n.read_from_notice(&id, &chat).await?),
                None => Err(Error::unsupported(v::MARK_UNREAD)),
            }
        }
        "set_auto_delete" => json(
            has(n.auto_delete(), v::AUTO_DELETE)?
                .set_auto_delete(&a.id()?, &a.chat()?, a.req("seconds")?)
                .await?,
        ),
        "search_chats" => json(
            has(n.search(), v::SEARCH)?
                .search_chats(&a.id()?, &a.req::<String>("query")?)
                .await?,
        ),
        "search_messages" => json(
            has(n.search(), v::SEARCH)?
                .search_messages(&a.id()?, &a.req::<String>("query")?)
                .await?,
        ),
        // The page's search in one chat, by one sender when it names one.
        "search_chat_messages" => json(
            has(n.search(), v::SEARCH)?
                .search_chat_from(
                    &a.id()?,
                    &a.chat()?,
                    &a.req::<String>("query")?,
                    a.opt::<String>("sender")?.as_deref(),
                )
                .await?,
        ),
        "chat_members" => json(
            has(n.search(), v::SEARCH)?
                .chat_members(&a.id()?, &a.chat()?, &a.req::<String>("query")?)
                .await?,
        ),
        "messages_around" => json(
            has(n.jump(), v::JUMP)?
                .messages_around(&a.id()?, &a.chat()?, &a.message()?)
                .await?,
        ),
        "messages_after" => json(
            has(n.jump(), v::JUMP)?
                .messages_after(&a.id()?, &a.chat()?, &a.req::<String>("after")?)
                .await?,
        ),
        "send_poll" => json(
            has(n.polls(), v::POLLS)?
                .send_poll(
                    &a.id()?,
                    &a.chat()?,
                    &a.req::<NewPoll>("poll")?,
                    &a.opt::<SendOptions>("options")?.unwrap_or_default(),
                )
                .await?,
        ),
        "vote" => json(
            has(n.polls(), v::POLLS)?
                .vote(
                    &a.id()?,
                    &a.chat()?,
                    &a.message()?,
                    &a.req::<Vec<i32>>("optionIds")?,
                )
                .await?,
        ),
        "poll_voters" => json(
            has(n.polls(), v::POLLS)?
                .poll_voters(&a.id()?, &a.chat()?, &a.message()?, a.req("optionId")?)
                .await?,
        ),
        "stop_poll" => json(
            has(n.polls(), v::POLLS)?
                .stop_poll(&a.id()?, &a.chat()?, &a.message()?)
                .await?,
        ),
        // A network without locations or contacts of its own gets them as
        // text: a map link, or the name and the number.
        "send_location" => {
            let (id, chat) = (a.id()?, a.chat()?);
            let location = a.req::<NewLocation>("location")?;
            let options = a.opt::<SendOptions>("options")?.unwrap_or_default();
            json(match n.locations() {
                Some(native) => {
                    native
                        .send_location(&id, &chat, &location, &options)
                        .await?
                }
                None => {
                    if let Some(problem) = location.problem() {
                        return Err(Error::new(problem));
                    }
                    n.send_message(&id, &chat, &location.as_text(), None, &options)
                        .await?
                }
            })
        }
        "start_live_location" => json(
            has(n.live_locations(), v::LIVE_LOCATIONS)?
                .start_live_location(
                    &a.id()?,
                    &a.chat()?,
                    &a.req::<LivePoint>("point")?,
                    a.req("seconds")?,
                )
                .await?,
        ),
        "move_live_location" => json(
            has(n.live_locations(), v::LIVE_LOCATIONS)?
                .move_live_location(
                    &a.id()?,
                    &a.chat()?,
                    &a.message()?,
                    &a.req::<LivePoint>("point")?,
                )
                .await?,
        ),
        "stop_live_location" => json(
            has(n.live_locations(), v::LIVE_LOCATIONS)?
                .stop_live_location(&a.id()?, &a.chat()?, &a.message()?)
                .await?,
        ),
        "live_shares" => json(
            has(n.live_locations(), v::LIVE_LOCATIONS)?
                .live_shares(&a.id()?)
                .await?,
        ),
        "send_contact" => {
            let (id, chat) = (a.id()?, a.chat()?);
            let contact = a.req::<Contact>("contact")?;
            let options = a.opt::<SendOptions>("options")?.unwrap_or_default();
            json(match n.contacts() {
                Some(native) => native.send_contact(&id, &chat, &contact, &options).await?,
                None => {
                    n.send_message(&id, &chat, &contact.as_text(), None, &options)
                        .await?
                }
            })
        }
        "contacts" => json(has(n.contacts(), v::CONTACTS)?.contacts(&a.id()?).await?),
        "contact_chat" => json(
            has(n.contacts(), v::CONTACTS)?
                .contact_chat(&a.id()?, &a.req::<Contact>("contact")?)
                .await?,
        ),
        "scheduled_messages" => json(
            has(n.scheduling(), v::SCHEDULED)?
                .scheduled_messages(&a.id()?, &a.chat()?)
                .await?,
        ),
        "reschedule" => json(
            has(n.scheduling(), v::SCHEDULED)?
                .reschedule(
                    &a.id()?,
                    &a.chat()?,
                    &a.message()?,
                    a.opt::<Schedule>("schedule")?,
                )
                .await?,
        ),
        "sticker_packs" => json(
            has(n.stickers(), v::STICKERS)?
                .sticker_packs(&a.id()?)
                .await?,
        ),
        "sticker_pack" => json(
            has(n.stickers(), v::STICKERS)?
                .sticker_pack(&a.id()?, &a.req::<String>("setId")?)
                .await?,
        ),
        "sticker_pack_named" => json(
            has(n.stickers(), v::STICKERS)?
                .sticker_pack_named(&a.id()?, &a.req::<String>("name")?)
                .await?,
        ),
        "recent_stickers" => json(
            has(n.stickers(), v::STICKERS)?
                .recent_stickers(&a.id()?)
                .await?,
        ),
        "search_stickers" => json(
            has(n.stickers(), v::STICKERS)?
                .search_stickers(&a.id()?, &a.req::<String>("query")?)
                .await?,
        ),
        "set_sticker_pack_installed" => json(
            has(n.stickers(), v::STICKERS)?
                .set_sticker_pack_installed(
                    &a.id()?,
                    &a.req::<String>("setId")?,
                    a.req("installed")?,
                )
                .await?,
        ),
        "send_sticker" => json(
            has(n.stickers(), v::STICKERS)?
                .send_sticker_as(
                    &a.id()?,
                    &a.chat()?,
                    a.req::<StickerItem>("sticker")?,
                    a.opt::<String>("replyTo")?.as_deref(),
                    &a.opt::<SendOptions>("options")?.unwrap_or_default(),
                )
                .await?,
        ),
        "custom_emoji" => json(
            has(n.custom_emojis(), v::CUSTOM_EMOJI)?
                .custom_emoji(&a.id()?, &a.req::<Vec<String>>("ids")?)
                .await?,
        ),
        "forum_topics" => json(
            has(n.forums(), v::FORUMS)?
                .forum_topics(&a.id()?, &a.chat()?, a.opt::<String>("next")?.as_deref())
                .await?,
        ),
        "forum_topic" => json(
            has(n.forums(), v::FORUMS)?
                .forum_topic(&a.id()?, &a.chat()?, a.req("topicId")?)
                .await?,
        ),
        "create_forum" => json(
            has(n.forums(), v::FORUMS)?
                .create_forum(&a.id()?, &a.req::<String>("title")?)
                .await?,
        ),
        "make_forum" => json(
            has(n.forums(), v::FORUMS)?
                .make_forum(&a.id()?, &a.chat()?)
                .await?,
        ),
        "comment_thread" => json(
            has(n.comments(), v::COMMENTS)?
                .comment_thread(&a.id()?, &a.chat()?, &a.message()?)
                .await?,
        ),
        "discussion_group" => json(
            has(n.comments(), v::COMMENTS)?
                .discussion_group(&a.id()?, &a.chat()?)
                .await?,
        ),
        "set_discussion_group" => json(
            has(n.comments(), v::COMMENTS)?
                .set_discussion_group(
                    &a.id()?,
                    &a.req::<String>("channelId")?,
                    &a.req::<String>("groupId")?,
                )
                .await?,
        ),
        "membership" => json(
            has(n.joining(), v::JOIN)?
                .membership(&a.id()?, &a.chat()?)
                .await?,
        ),
        "open_link" => json(
            has(n.joining(), v::JOIN)?
                .open_link(&a.id()?, &a.req::<String>("url")?)
                .await?,
        ),
        "join_chat" => json(
            has(n.joining(), v::JOIN)?
                .join_chat(&a.id()?, &a.chat()?)
                .await?,
        ),
        "join_by_invite" => json(
            has(n.joining(), v::JOIN)?
                .join_by_invite(&a.id()?, &a.req::<String>("link")?)
                .await?,
        ),
        "invite_link" => json(
            has(n.joining(), v::JOIN)?
                .invite_link(&a.id()?, &a.chat()?)
                .await?,
        ),
        "chat_profile" => json(
            has(n.profiles(), v::PROFILE)?
                .chat_profile(&a.id()?, &a.chat()?)
                .await?,
        ),
        "shared_media" => json(
            has(n.profiles(), v::PROFILE)?
                .shared_media(
                    &a.id()?,
                    &a.chat()?,
                    a.req::<SharedKind>("kind")?,
                    a.opt::<String>("from")?.as_deref(),
                    a.opt::<String>("topic")?.as_deref(),
                )
                .await?,
        ),
        "shared_counts" => json(
            has(n.profiles(), v::PROFILE)?
                .shared_counts(&a.id()?, &a.chat()?, a.opt::<String>("topic")?.as_deref())
                .await?,
        ),
        "saved_messages" => json(
            has(n.saved(), v::SAVED_MESSAGES)?
                .saved_messages(&a.id()?)
                .await?,
        ),
        "saved_topics" => json(
            has(n.saved_topic_list(), v::SAVED_TOPICS)?
                .saved_topics(&a.id()?)
                .await?,
        ),
        "saved_topic_messages" => json(
            has(n.saved_topic_list(), v::SAVED_TOPICS)?
                .saved_topic_messages(
                    &a.id()?,
                    &a.req::<String>("topic")?,
                    a.opt::<String>("from")?.as_deref(),
                )
                .await?,
        ),
        "backup" => json(
            has(n.backups(), v::BACKUP)?
                .backup(&a.id()?, &a.chat()?)
                .await?,
        ),
        "backup_check" => json(has(n.backups(), v::BACKUP)?.backup_check(&a.id()?).await?),
        "backup_restore" => json(
            has(n.backups(), v::BACKUP)?
                .backup_restore(
                    &a.id()?,
                    a.req::<BackupMethod>("method")?,
                    a.opt::<String>("secret")?,
                )
                .await?,
        ),
        "first_message" => json(
            has(n.backfill(), v::FIRST_MESSAGE)?
                .first_message(&a.id()?, &a.chat()?)
                .await?,
        ),
        "cancel_first_message" => json(
            has(n.backfill(), v::FIRST_MESSAGE)?
                .cancel_first_message(&a.id()?, &a.chat()?)
                .await?,
        ),
        "background_download" => json(
            has(n.backfill(), v::FIRST_MESSAGE)?
                .set_background_download(&a.id()?, a.req("on")?)
                .await?,
        ),
        "translate" => json(
            has(n.translation(), v::TRANSLATE)?
                .translate(
                    &a.id()?,
                    &a.chat()?,
                    &a.message()?,
                    &a.req::<String>("language")?,
                )
                .await?,
        ),
        "message_details" => json(
            has(n.details(), v::DETAILS)?
                .message_details(&a.id()?, &a.chat()?, &a.message()?)
                .await?,
        ),
        "deleted_messages" => json(
            has(n.kept_deletes(), v::KEPT)?
                .deleted_messages(&a.id()?, &a.chat()?)
                .await?,
        ),
        "clear_deleted" => json(
            has(n.kept_deletes(), v::KEPT)?
                .clear_deleted(&a.id()?, &a.chat()?)
                .await?,
        ),
        "open_secret" => json(
            has(n.secret_media(), v::SECRET_MEDIA)?
                .open_secret(&a.id()?, &a.chat()?, &a.message()?)
                .await?,
        ),
        "keep" => json(
            has(n.secret_media(), v::SECRET_MEDIA)?
                .keep(&a.id()?, &a.chat()?, &a.message()?)
                .await?,
        ),
        "open_content" => json(
            has(n.listened(), v::LISTENED)?
                .open_content(&a.id()?, &a.chat()?, &a.message()?)
                .await?,
        ),
        "confirm_qr" => json(
            has(n.approve_login(), v::APPROVE_LOGIN)?
                .confirm_qr(&a.id()?, &a.req::<String>("link")?)
                .await?,
        ),
        "clone_wanted" => json(
            has(n.clone_logins(), v::CLONE_LOGIN)?
                .clone_wanted(&a.id()?)
                .await?,
        ),
        "clone_login" => json(
            has(n.clone_logins(), v::CLONE_LOGIN)?
                .clone_login(&a.id()?)
                .await?,
        ),
        "clone_password" => json(
            has(n.clone_logins(), v::CLONE_LOGIN)?
                .clone_password(&a.id()?, &a.req::<String>("password")?)
                .await?,
        ),
        "clone_cancel" => json(
            has(n.clone_logins(), v::CLONE_LOGIN)?
                .clone_cancel(&a.id()?)
                .await?,
        ),
        "message_requests" => json(
            has(n.requests(), v::REQUESTS)?
                .message_requests(&a.id()?)
                .await?,
        ),
        "answer_request" => json(
            has(n.requests(), v::REQUESTS)?
                .answer_request(&a.id()?, &a.chat()?, a.req("accept")?)
                .await?,
        ),
        "find_people" => json(
            has(n.people(), v::PEOPLE)?
                .find_people(&a.id()?, &a.req::<String>("query")?)
                .await?,
        ),
        "person" => json(
            has(n.people(), v::PEOPLE)?
                .person(&a.id()?, &a.req::<String>("user")?)
                .await?,
        ),
        "person_of_chat" => json(
            has(n.people(), v::PEOPLE)?
                .person_of_chat(&a.id()?, &a.chat()?)
                .await?,
        ),
        "relate" => json(
            has(n.people(), v::PEOPLE)?
                .relate(
                    &a.id()?,
                    &a.req::<String>("user")?,
                    a.req("action")?,
                    &a.opt::<String>("note")?.unwrap_or_default(),
                )
                .await?,
        ),
        "people_asking" => json(has(n.people(), v::PEOPLE)?.people_asking(&a.id()?).await?),
        "person_chat" => json(
            has(n.people(), v::PEOPLE)?
                .person_chat(&a.id()?, &a.req::<String>("user")?)
                .await?,
        ),
        "match_contacts" => json(
            has(n.match_contact(), v::MATCH_CONTACTS)?
                .match_contacts(&a.id()?, &a.req::<Vec<Contact>>("contacts")?)
                .await?,
        ),
        "profile_photos" => json(
            has(n.photos_of(), v::PROFILE_PHOTOS)?
                .profile_photos(
                    &a.id()?,
                    &a.req::<String>("user")?,
                    a.opt::<String>("from")?.as_deref(),
                )
                .await?,
        ),
        "chat_photos" => json(
            has(n.photos_of(), v::PROFILE_PHOTOS)?
                .chat_photos(&a.id()?, &a.chat()?, a.opt::<String>("from")?.as_deref())
                .await?,
        ),
        "add_own_photo" => json(
            has(n.own_photos(), v::OWN_PHOTOS)?
                .add_own_photo(&a.id()?, a.req::<Upload>("upload")?)
                .await?,
        ),
        "set_own_photo" => json(
            has(n.own_photos(), v::OWN_PHOTOS)?
                .set_own_photo(&a.id()?, &a.req::<String>("photo")?)
                .await?,
        ),
        "delete_own_photo" => json(
            has(n.own_photos(), v::OWN_PHOTOS)?
                .delete_own_photo(&a.id()?, &a.req::<String>("photo")?)
                .await?,
        ),
        "add_chat_photo" => json(
            has(n.own_photos(), v::OWN_PHOTOS)?
                .add_chat_photo(&a.id()?, &a.chat()?, a.req::<Upload>("upload")?)
                .await?,
        ),
        "delete_chat_photo" => json(
            has(n.own_photos(), v::OWN_PHOTOS)?
                .delete_chat_photo(&a.id()?, &a.chat()?, &a.req::<String>("photo")?)
                .await?,
        ),
        "carrier_texts" => json(
            has(n.carrier_text(), v::CARRIER_TEXTS)?
                .carrier_texts(&a.id()?)
                .await?,
        ),
        "set_carrier_texts" => json(
            has(n.carrier_text(), v::CARRIER_TEXTS)?
                .set_carrier_texts(&a.id()?, a.req("on")?)
                .await?,
        ),
        "group_members" => json(
            has(n.member_lists(), v::GROUP_MEMBERS)?
                .group_members(&a.id()?, &a.chat()?, a.opt::<String>("from")?.as_deref())
                .await?,
        ),
        "sim_cards" => json(
            has(n.sims(), v::SIM_CARDS)?
                .sim_cards(&a.id()?, &a.chat()?)
                .await?,
        ),
        "set_sim_card" => json(
            has(n.sims(), v::SIM_CARDS)?
                .set_sim_card(&a.id()?, &a.chat()?, &a.req::<String>("sim")?)
                .await?,
        ),
        "own_bio" => json(has(n.bio(), v::OWN_BIO)?.own_bio(&a.id()?).await?),
        "own_bio_now" => json(has(n.bio(), v::OWN_BIO)?.own_bio_now(&a.id()?).await?),
        "set_own_bio" => json(
            has(n.bio(), v::OWN_BIO)?
                .set_own_bio(&a.id()?, &a.req::<String>("text")?)
                .await?,
        ),
        "story_authors" => json(
            has(n.story_feed(), v::STORIES)?
                .story_authors(&a.id()?)
                .await?,
        ),
        "stories" => json(
            has(n.story_feed(), v::STORIES)?
                .stories(&a.id()?, &a.req::<String>("user")?)
                .await?,
        ),
        "reply_to_story" => json(
            has(n.story_feed(), v::STORIES)?
                .reply_to_story(
                    &a.id()?,
                    &a.req::<String>("user")?,
                    &a.req::<String>("story")?,
                    &a.req::<String>("text")?,
                )
                .await?,
        ),
        "react_to_story" => json(
            has(n.story_feed(), v::STORIES)?
                .react_to_story(
                    &a.id()?,
                    &a.req::<String>("user")?,
                    &a.req::<String>("story")?,
                    &a.req::<String>("emoji")?,
                )
                .await?,
        ),
        "posts" => json(
            has(n.posts_of(), v::POSTS)?
                .posts(
                    &a.id()?,
                    &a.req::<String>("user")?,
                    a.opt::<String>("from")?.as_deref(),
                )
                .await?,
        ),
        "own_user_id" => json(
            has(n.group_admin(), v::GROUP_ADMIN)?
                .own_user_id(&a.id()?)
                .await?,
        ),
        "create_group" => json(
            has(n.group_admin(), v::GROUP_ADMIN)?
                .create_group(
                    &a.id()?,
                    &a.req::<String>("title")?,
                    &a.req::<Vec<String>>("members")?,
                )
                .await?,
        ),
        "leave_group" => json(
            has(n.group_admin(), v::GROUP_ADMIN)?
                .leave_group(&a.id()?, &a.chat()?)
                .await?,
        ),
        "delete_group" => json(
            has(n.group_admin(), v::GROUP_ADMIN)?
                .delete_group(&a.id()?, &a.chat()?)
                .await?,
        ),
        // The newer ones: crates/network/src/commands.rs.
        _ => match crm_chat_network::commands::answer(n, command, &a.0).await {
            Some(answer) => answer,
            None => Err(Error::new(format!("no such network command: {command}"))),
        },
    }
}

/// One network's row of what it can do: `features` is its row of the
/// page's `featuresOf` (`web/src/networks.ts`), `capabilities` every name
/// it has (`crm_chat_network::vocabulary`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub(crate) struct NetworkFeatures {
    pub(crate) network: &'static str,
    pub(crate) features: Vec<&'static str>,
    pub(crate) capabilities: Vec<&'static str>,
    /// The times `autoDelete` offers, in seconds.
    #[serde(rename = "autoDeleteTimes", skip_serializing_if = "<[i32]>::is_empty")]
    pub(crate) auto_delete_times: &'static [i32],
    /// The marks its texts take (`Markup::name`).
    pub(crate) markup: &'static str,
    /// Where its own links lead (`Joining::link_hosts`).
    #[serde(rename = "linkHosts", skip_serializing_if = "<[&str]>::is_empty")]
    pub(crate) link_hosts: &'static [&'static str],
}

/// What a network can do, read off the trait.
pub(crate) fn features_of(network: &dyn Network) -> NetworkFeatures {
    let capabilities = network.capabilities();
    NetworkFeatures {
        network: network.network().as_str(),
        features: capabilities.page_features(),
        capabilities: capabilities.names().collect(),
        auto_delete_times: network
            .auto_delete()
            .map_or(&[], |auto| auto.auto_delete_times()),
        markup: network.markup().name(),
        link_hosts: network
            .joining()
            .map_or(&[], |joining| joining.link_hosts()),
    }
}

/// What each registered network can do, from the trait; the page prefers it
/// to its own table (`featuresOf` in `web/src/networks.ts`). Networks not
/// on the trait yet are not listed: the page keeps its table for them.
#[tauri::command]
pub(crate) async fn network_capabilities(app: tauri::AppHandle) -> Vec<NetworkFeatures> {
    registry(&app)
        .into_iter()
        .flat_map(Registry::all)
        .map(|network| features_of(network.as_ref()))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use crm_chat_network::testing::{Bare, Everything};
    use crm_chat_network::Network;
    use serde_json::{json, Value};

    use super::{call, features_of, Args, Registry};
    use crate::contract::COMMANDS;

    fn args(value: Value) -> Args {
        match value {
            Value::Object(map) => Args(map),
            _ => panic!("arguments are an object"),
        }
    }

    fn run(network: &dyn Network, command: &str, value: Value) -> Result<Value, String> {
        tauri::async_runtime::block_on(call(network, command, &args(value))).map_err(String::from)
    }

    fn registry() -> Registry {
        Registry::new(vec![
            Arc::new(Bare::default()) as Arc<dyn Network>,
            Arc::new(Everything::default()),
        ])
    }

    #[test]
    fn a_raw_piece_has_its_place_in_the_headers() {
        let mut headers = tauri::http::HeaderMap::new();
        headers.insert("piece-account", "a".parse().expect("a header"));
        headers.insert("piece-offset", "0".parse().expect("a header"));
        let first = super::piece(b"clip", &headers);
        assert_eq!(
            Value::Object(first.0),
            json!({"id": "a", "offset": 0, "data": "Y2xpcA=="})
        );
        headers.insert("piece-part", "part-1".parse().expect("a header"));
        headers.insert("piece-offset", "2097152".parse().expect("a header"));
        let next = super::piece(b"clip", &headers);
        assert_eq!(
            Value::Object(next.0),
            json!({"id": "a", "part": "part-1", "offset": 2097152, "data": "Y2xpcA=="})
        );
    }

    #[test]
    fn a_network_without_places_gets_them_as_text() {
        let bare = Bare::default();
        let sent = run(
            &bare,
            "send_location",
            json!({ "id": "b", "chatId": "b:1",
                "location": { "latitude": 10.25, "longitude": 20.5, "title": "Old well" } }),
        )
        .expect("sent");
        let text = sent["text"].as_str().expect("text");
        assert!(text.starts_with("Old well\n"), "{text}");
        assert!(text.contains("mlat=10.250000&mlon=20.500000"), "{text}");
        let sent = run(
            &bare,
            "send_contact",
            json!({ "id": "b", "chatId": "b:1",
                "contact": { "name": "Ann", "phones": ["+1 555 0142"] } }),
        )
        .expect("sent");
        assert_eq!(sent["text"], "Ann\n+1 555 0142");
        // A live location cannot be text, and nowhere is no place.
        assert!(run(
            &bare,
            "start_live_location",
            json!({ "id": "b", "chatId": "b:1", "seconds": 900,
                "point": { "latitude": 1.0, "longitude": 1.0 } }),
        )
        .is_err());
        assert!(run(
            &bare,
            "send_location",
            json!({ "id": "b", "chatId": "b:1",
                "location": { "latitude": 91.0, "longitude": 0.0 } }),
        )
        .is_err());
    }

    #[test]
    fn a_registered_networks_commands_are_routed_to_it() {
        let registry = registry();
        let (network, command) = registry.route("whatsapp_messages").expect("routed");
        assert_eq!(network.network().as_str(), "whatsapp");
        assert_eq!(command, "messages");
        let (network, command) = registry.route("telegram_edit_message").expect("routed");
        assert_eq!(network.network().as_str(), "telegram");
        assert_eq!(command, "edit_message");
        // Not a contract command: the network's own module answers it.
        assert!(registry.route("whatsapp_link_media").is_none());
        // Not a registered network, or not a network at all.
        assert!(registry.route("messenger_messages").is_none());
        assert!(registry.route("open_link").is_none());
        assert!(registry.route("whatsappmessages").is_none());
        assert!(registry.get("discord").is_none());
        assert!(registry.get("whatsapp").is_some());
    }

    /// A command of WhatsApp's own beside the contract's would never be
    /// called, and be forgotten when the contract's gains an argument.
    #[test]
    fn whatsapp_has_the_contracts_commands_alone() {
        let real = super::registrations().len();
        assert!(cfg!(feature = "mock-network") || real > 0);
        assert!(!include_str!("whatsapp.rs").contains("tauri::command"));
        assert!(!include_str!("../build.rs").contains("\"whatsapp_"));
        for command in ["send_message", "set_privacy", "starred", "set_auto_delete"] {
            let name = format!("whatsapp_{command}");
            assert_eq!(
                registry().route(&name).map(|(_, known)| known),
                Some(command)
            );
        }
    }

    /// No variable set: the mock as Telegram, and no second one.
    #[cfg(feature = "mock-network")]
    #[test]
    fn a_test_build_registers_the_mock_alone() {
        let root = std::env::temp_dir().join(format!("crm-chat-alone-{}", std::process::id()));
        let _runtime = tauri::async_runtime::handle().inner().enter();
        let networks: Vec<_> = super::registrations()
            .into_iter()
            .map(|make| make(&root).network())
            .collect();
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(networks, [crm_chat_core::Network::Telegram]);
    }

    /// The mock offers what the network it poses as does, and no more
    /// (`crates/mock-network/poses.json`): held here against each real
    /// client. `CRM_CHAT_WRITE_POSES=1` writes the rows anew. Signal's
    /// client is only in a build with `agpl-signal`: elsewhere its row is
    /// not looked at. A test build registers no real network to compare
    /// with.
    #[cfg(not(feature = "mock-network"))]
    #[test]
    fn the_mock_poses_as_the_networks_are() {
        use crm_chat_mock_network::poses::{table, Pose};
        let root = std::env::temp_dir().join(format!("crm-chat-poses-{}", std::process::id()));
        let _runtime = tauri::async_runtime::handle().inner().enter();
        let mut real = table().clone();
        for make in super::registrations() {
            let network = make(&root);
            let name = network.network().as_str();
            if let Some(forwards) = network.forwards() {
                let mock = crm_chat_mock_network::MockNetwork::posing_as(
                    root.join("mock").join(name),
                    network.network(),
                );
                assert_eq!(
                    mock.forwards().map(|mock| mock.names_origin()),
                    Some(forwards.names_origin()),
                    "whether {name} says whose a forwarded message was"
                );
            }
            real.insert(
                name.to_owned(),
                Pose {
                    logins: network.login_kinds().to_vec(),
                    capabilities: features_of(network.as_ref())
                        .capabilities
                        .into_iter()
                        .map(str::to_owned)
                        .collect(),
                },
            );
        }
        let _ = std::fs::remove_dir_all(&root);
        if std::env::var_os("CRM_CHAT_WRITE_POSES").is_some() {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../crates/mock-network/poses.json");
            let mut text = serde_json::to_string_pretty(&real).expect("a table");
            text.push('\n');
            std::fs::write(path, text).expect("written");
            return;
        }
        for (name, pose) in &real {
            assert_eq!(
                table().get(name),
                Some(pose),
                "the mock's {name} is not the client's: run this test with CRM_CHAT_WRITE_POSES=1"
            );
        }
    }

    #[test]
    fn discords_page_commands_are_answered_by_the_trait() {
        let root =
            std::env::temp_dir().join(format!("crm-chat-dispatch-discord-{}", std::process::id()));
        let discord: Arc<dyn Network> = Arc::new(crm_chat_discord::page::Accounts::new(&root));
        let registry = Registry::new(vec![Arc::clone(&discord)]);
        // Every command Discord's own module answered before it was on the
        // trait.
        for command in [
            "restore",
            "begin_login",
            "poll",
            "logout",
            "load_account",
            "chat_previews",
            "forum_topics",
            "forum_topic",
            "messages",
            "updates",
            "send_message",
            "edit_message",
            "delete_messages",
            "message_actions",
            "react",
            "mark_read",
            "set_draft",
            "chat_action",
            "file",
            "file_path",
            "save_file",
            "upload_part",
            "upload_abort",
            "send_media",
            "send_album",
            "pinned_message",
            "presence",
            "set_online",
            "open_content",
            "network_changed",
        ] {
            let (network, routed) = registry
                .route(&format!("discord_{command}"))
                .unwrap_or_else(|| panic!("discord_{command} is not routed"));
            assert_eq!(network.network().as_str(), "discord");
            assert_eq!(routed, command);
        }
        assert_eq!(run(&*discord, "restore", json!({})), Ok(json!([])));
        let not_in = Err("Discord account is not logged in".to_owned());
        let topics = json!({ "id": "a", "chatId": "a:1", "topicId": 1 });
        assert_eq!(run(&*discord, "forum_topics", topics.clone()), not_in);
        assert_eq!(run(&*discord, "forum_topic", topics), not_in);
        let pinned = json!({ "id": "a", "chatId": "a:1" });
        assert_eq!(run(&*discord, "pinned_message", pinned.clone()), not_in);
        // Who is online is asked of an account that is logged in.
        assert_eq!(run(&*discord, "presence", pinned), not_in);
        assert_eq!(
            run(&*discord, "network_changed", json!({ "id": "a" })),
            Ok(Value::Null)
        );
        assert!(!root.exists());
    }

    #[test]
    fn a_later_registration_of_the_same_network_stands_in() {
        // `Everything` answers Telegram: a second one replaces the first, as
        // the mock replaces the network it poses as in a test build.
        let first = Arc::new(Everything::default()) as Arc<dyn Network>;
        let second = Arc::new(Everything::default()) as Arc<dyn Network>;
        let registry = Registry::new(vec![
            Arc::clone(&first),
            Arc::new(Bare::default()),
            Arc::clone(&second),
        ]);
        assert_eq!(registry.all().count(), 2);
        let (routed, _) = registry.route("telegram_messages").expect("routed");
        assert!(Arc::ptr_eq(routed, &second));
    }

    #[test]
    fn a_window_login_stays_with_the_shells_own_module() {
        let root =
            std::env::temp_dir().join(format!("crm-chat-dispatch-window-{}", std::process::id()));
        let registry = Registry::new(vec![
            Arc::new(crm_chat_messenger::page::Accounts::new(
                root.join("messenger"),
                crm_chat_messenger::ReceiptPolicy::All,
            )) as Arc<dyn Network>,
            Arc::new(crm_chat_instagram::page::Accounts::new(
                root.join("instagram"),
            )),
            Arc::new(crm_chat_tiktok::page::Accounts::new(root.join("tiktok"))),
            // Discord logs in with a QR code: the trait has it all.
            Arc::new(crm_chat_discord::page::Accounts::new(root.join("discord"))),
        ]);
        let every = |_| true;
        for network in ["messenger", "instagram", "tiktok"] {
            for command in super::WINDOW_LOGIN_COMMANDS {
                let command = format!("{network}_{command}");
                assert!(
                    registry.route(&command).is_some(),
                    "{command} is a contract command"
                );
                assert!(
                    registry.route_from_page(&command, every).is_none(),
                    "{command} goes to the trait"
                );
                // No module of its own in this shell: the trait answers.
                assert!(registry.route_from_page(&command, |_| false).is_some());
            }
            let (_, command) = registry
                .route_from_page(&format!("{network}_messages"), every)
                .expect("routed");
            assert_eq!(command, "messages");
        }
        // Discord has no module of its own: its login window is the
        // trait's (`trait_login.rs`), opened from `dispatch::invoke`.
        let no_module = |network: crm_chat_core::Network| network.as_str() != "discord";
        for command in super::WINDOW_LOGIN_COMMANDS {
            let (network, _) = registry
                .route_from_page(&format!("discord_{command}"), no_module)
                .expect("routed");
            assert_eq!(network.network().as_str(), "discord");
        }
        assert!(!root.exists());
    }

    #[test]
    fn every_contract_command_is_answered() {
        // Each command reaches the trait: it may fail for its arguments or
        // in the test network, but it is never unknown to the dispatcher.
        let network = Everything::default();
        for command in COMMANDS.iter().filter(|command| **command != "save_file") {
            if let Err(error) = run(&network, command, json!({ "id": "a" })) {
                assert!(
                    !error.starts_with("no such network command"),
                    "{command} is not dispatched"
                );
            }
        }
        assert_eq!(
            run(&network, "unheard_of", json!({ "id": "a" })),
            Err("no such network command: unheard_of".into())
        );
    }

    #[test]
    fn commands_are_unique() {
        let unique = COMMANDS.iter().collect::<std::collections::BTreeSet<_>>();
        assert_eq!(unique.len(), COMMANDS.len());
    }

    #[test]
    fn core_commands_take_the_pages_arguments() {
        let network = Bare::default();
        network.receive("a:1", "hello");
        let sent = run(
            &network,
            "send_message",
            json!({ "id": "a", "chatId": "a:1", "text": "hi", "replyTo": "1" }),
        )
        .expect("sent");
        assert_eq!(sent["text"], "hi");
        assert_eq!(sent["outgoing"], true);
        let history =
            run(&network, "messages", json!({ "id": "a", "chatId": "a:1" })).expect("history");
        let texts = history
            .as_array()
            .expect("a list")
            .iter()
            .map(|message| message["text"].as_str().unwrap_or_default().to_owned())
            .collect::<Vec<_>>();
        assert_eq!(texts, ["hello", "hi"]);
        assert_eq!(network.unread("a:1"), 1);
        run(
            &network,
            "mark_read",
            json!({ "id": "a", "chatId": "a:1", "messageIds": ["1"] }),
        )
        .expect("read");
        assert_eq!(network.unread("a:1"), 0);
        let part = run(
            &network,
            "upload_part",
            json!({ "id": "a", "part": null, "offset": 0, "data": "aGVsbG8=" }),
        )
        .expect("a part");
        assert_eq!(part, "part-1");
        assert_eq!(network.uploaded(), 5);
        assert_eq!(
            run(&network, "updates", json!({ "id": "a", "first": true })),
            Ok(json!([]))
        );
        assert_eq!(
            run(&network, "messages", json!({ "id": "a" })),
            Err("missing required key chatId".into())
        );
    }

    #[test]
    fn a_login_begins_as_the_page_asks() {
        let network = Bare::default();
        // WhatsApp's page names no method: its QR code.
        let step = run(&network, "begin_login", json!({ "id": "n" })).expect("begins");
        assert_eq!(step["_tag"], "Qr");
        // Telegram's page says `qr` and `phone`.
        assert!(run(&network, "begin_login", json!({ "id": "n", "qr": true })).is_ok());
        assert!(run(
            &network,
            "begin_login",
            json!({ "id": "n", "qr": false, "phone": "+3160" })
        )
        .is_err());
        assert!(run(&network, "submit_code", json!({ "id": "n", "code": "1" })).is_err());
        let polled = run(&network, "poll", json!({ "id": "n" })).expect("polled");
        assert_eq!(polled["_tag"], "Authorized");
    }

    #[test]
    fn a_file_is_asked_of_the_network_its_account_is_open_on() {
        let find =
            |registry: &Registry| tauri::async_runtime::block_on(registry.file_path("someone", 7));
        // On none: whoever asked looks elsewhere (Telegram's own client).
        assert!(find(&Registry::new(vec![])).is_none());
        // On one: its answer, here that it has no such file.
        assert!(matches!(find(&registry()), Some(Err(_))));
    }

    #[test]
    fn a_missing_capability_is_unsupported() {
        let bare = Bare::default();
        let ask = json!({
            "id": "a", "chatId": "a:1", "messageId": "1", "text": "new", "muted": true
        });
        assert_eq!(
            run(&bare, "edit_message", ask.clone()),
            Err("not on this network: edit".into())
        );
        assert_eq!(
            run(&bare, "set_muted", ask.clone()),
            Err("not on this network: mute".into())
        );
        assert_eq!(
            run(&bare, "sticker_packs", ask.clone()),
            Err("not on this network: stickers".into())
        );
        // Everything has the capability: the call reaches it (its test
        // network then refuses).
        assert_eq!(
            run(&Everything::default(), "edit_message", ask),
            Err("not in this test network".into())
        );
    }

    #[test]
    fn features_come_from_the_trait() {
        let bare = features_of(&Bare::default());
        assert_eq!(bare.network, "whatsapp");
        // The trait's own: photos and files are taken unless a network says
        // otherwise.
        assert_eq!(bare.features, ["photos", "files", "pictureFiles", "ghost"]);
        assert_eq!(
            bare.capabilities,
            ["files", "ghost", "loginQr", "photos", "pictureFiles"]
        );
        let everything = features_of(&Everything::default());
        assert_eq!(
            everything.features,
            crm_chat_network::vocabulary::PAGE_FEATURES
        );
    }
}
